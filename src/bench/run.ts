/**
 * bun run bench [--models sonnet,deepseek-flash,ollama:qwen3:4b] [--reps 5] [--tasks id,id]
 *
 * Runs the fixed tasks (bench/tasks.ts) on each model and records every execution for /learning.
 * Claude runs on the plan (its cost is shown as the API would charge); DeepSeek is paid; Ollama is
 * free and refused when the model does not fit in the free memory, so the computer never swaps.
 *
 * An execution that could not happen (backend down, no key) is reported and not recorded: it says
 * nothing about the model.
 */
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { knowledgeAvailable, knowledgeMcpServer } from "../lib/knowledge.js";
import { benchFile, type BenchRow } from "../lib/learning.js";
import { deepseekCost, deepseekEnv, deepseekKey, deepseekModel, isDeepseekModel, type ModelTokens } from "../providers/deepseek.js";
import { sandboxAvailable, TASK_SET, TASKS, type Task } from "./tasks.js";
import { appendJsonl } from "../lib/jsonl.js";

const OLLAMA = process.env.OLLAMA_HOST?.startsWith("http") ? process.env.OLLAMA_HOST : "http://127.0.0.1:11434";
const SYSTEM = "Responda em português, de forma direta, seguindo exatamente o formato pedido.";
const TIMEOUT = 5 * 60_000;

interface Answer {
  text: string;
  cost: number;
}

function run(cmd: string, args: string[], input: string, cwd: string, env = process.env): Promise<string> {
  return new Promise((resolve, reject) => {
    const p = spawn(cmd, args, { cwd, env, timeout: TIMEOUT });
    let out = "";
    let err = "";
    p.stdout.on("data", (d) => (out += d));
    p.stderr.on("data", (d) => (err += d));
    p.on("error", reject);
    p.on("close", (code) => (code === 0 ? resolve(out) : reject(new Error((err.trim() || out.trim() || `exit ${code}`).slice(-300)))));
    p.stdin.on("error", () => {});
    p.stdin.end(input);
  });
}

async function askClaude(model: string, prompt: string, cwd: string): Promise<Answer> {
  const deepseek = isDeepseekModel(model);
  let env = process.env;
  if (deepseek) {
    const key = deepseekKey();
    if (!key) throw new Error("no DeepSeek key: use /deepseek in phx");
    env = deepseekEnv(model, key);
  }
  const args = ["-p", "--output-format", "json", "--model", deepseek ? deepseekModel(model) : model, "--effort", "low", "--tools", "", "--strict-mcp-config", "--setting-sources", "", "--no-session-persistence", "--system-prompt", SYSTEM];
  const r = JSON.parse(await run("claude", args, prompt, cwd, env)) as { is_error?: boolean; result?: string; total_cost_usd?: number; modelUsage?: Record<string, ModelTokens> };
  if (r.is_error || typeof r.result !== "string") throw new Error((r.result ?? "no answer").slice(0, 300));
  return { text: r.result, cost: deepseek ? deepseekCost(r.modelUsage ?? {}) : (r.total_cost_usd ?? 0) };
}

async function askOllama(name: string, prompt: string): Promise<Answer> {
  const res = await fetch(`${OLLAMA}/api/chat`, {
    method: "POST",
    body: JSON.stringify({
      model: name,
      stream: false,
      keep_alive: "1m",
      options: { num_ctx: 4096 },
      messages: [{ role: "system", content: SYSTEM }, { role: "user", content: prompt }],
    }),
    signal: AbortSignal.timeout(TIMEOUT),
  });
  const body = (await res.json()) as { error?: string; message?: { content: string } };
  if (!res.ok || !body.message) throw new Error(body.error ?? `Ollama: HTTP ${res.status}`);
  return { text: body.message.content.replace(/<think>[\s\S]*?<\/think>/g, "").trim(), cost: 0 };
}

const ollamaName = (model: string) => (model.startsWith("ollama:") ? model.slice("ollama:".length) : undefined);

/** Why `name` should not be loaded now, or undefined when it fits (or already is in memory). */
async function ollamaProblem(name: string): Promise<string | undefined> {
  const get = async (path: string) => ((await (await fetch(OLLAMA + path, { signal: AbortSignal.timeout(5000) })).json()) as { models?: { name: string; size: number }[] }).models ?? [];
  try {
    const same = (m: { name: string }) => m.name === name || m.name === `${name}:latest`;
    const found = (await get("/api/tags")).find(same);
    if (!found) return `not installed: ollama pull ${name}`;
    if ((await get("/api/ps")).some(same)) return undefined;
    const free = Number(/MemAvailable:\s+(\d+)/.exec(readFileSync("/proc/meminfo", "utf8"))?.[1] ?? Infinity) * 1024;
    // The weights, about 0.6 GB of context, and 1 GB left for everything else.
    const need = found.size + 1.6e9;
    if (free < need) return `needs ${(need / 1e9).toFixed(1)} GB free and there are ${(free / 1e9).toFixed(1)}: close some programs or use a smaller model`;
    return undefined;
  } catch {
    return "Ollama is not running";
  }
}

/** The passages phx's own search finds, so every model answers from the same pages. */
async function passages(query: string, cwd: string): Promise<string> {
  const python = knowledgeMcpServer()!.command;
  const hits = JSON.parse(await run(python, ["-m", "phx_knowledge.cli", "search", query, "-k", "4", "--json"], "", cwd)) as { ref: string; text: string }[];
  return hits.map((h) => `[${h.ref}]\n${h.text}`).join("\n\n");
}

function option(name: string): string | undefined {
  const at = process.argv.indexOf(`--${name}`);
  return at < 0 ? undefined : process.argv[at + 1];
}

async function main(): Promise<number> {
  const models = (option("models") ?? "sonnet").split(",").map((m) => m.trim()).filter(Boolean);
  const reps = Number(option("reps") ?? 5);
  const only = option("tasks")?.split(",");
  if (!Number.isInteger(reps) || reps < 1 || reps > 20) {
    console.error("--reps takes a number from 1 to 20");
    return 1;
  }
  let tasks = TASKS.filter((t) => !only || only.includes(t.id));
  if (!sandboxAvailable()) {
    console.log("! code tasks skipped: bubblewrap (bwrap) is not installed");
    tasks = tasks.filter((t) => t.type !== "code");
  }
  if (!knowledgeAvailable()) {
    console.log("! book tasks skipped: the library is not installed (knowledge/setup.sh)");
    tasks = tasks.filter((t) => t.type !== "books");
  }
  if (!tasks.length) {
    console.error("no task to run");
    return 1;
  }

  const cwd = mkdtempSync(join(tmpdir(), "phx-bench-"));
  const id = new Date().toISOString();
  let failures = 0;
  try {
    const prompts = new Map<Task, string>();
    for (const t of tasks) {
      if (t.search) console.log(`searching the books for ${t.id}…`);
      prompts.set(t, t.search ? `Trechos dos livros:\n\n${await passages(t.search, cwd)}\n\n${t.prompt}` : t.prompt);
    }
    for (const model of models) {
      const local = ollamaName(model);
      const problem = local ? await ollamaProblem(local) : undefined;
      console.log(`\n${model}`);
      if (problem) {
        console.log(`  ! skipped: ${problem}`);
        failures++;
        continue;
      }
      let right = 0;
      let done = 0;
      let cost = 0;
      for (const task of tasks) {
        let marks = "";
        for (let rep = 1; rep <= reps; rep++) {
          const started = Date.now();
          try {
            const answer = local ? await askOllama(local, prompts.get(task)!) : await askClaude(model, prompts.get(task)!, cwd);
            const ok = task.check(answer.text);
            const row: BenchRow = { at: new Date().toISOString(), set: TASK_SET, run: id, rep, task: task.id, type: task.type, model, ok, cost_usd: answer.cost, ms: Date.now() - started };
            appendJsonl(benchFile(), row);
            done++;
            cost += answer.cost;
            if (ok) right++;
            marks += ok ? "✓" : "✗";
          } catch (err) {
            failures++;
            marks += "!";
            console.log(`  ! ${task.id}: ${(err as Error).message}`);
          }
        }
        console.log(`  ${marks.padEnd(reps)}  ${task.id}`);
      }
      if (done) console.log(`  ${right}/${done} right (${Math.round((100 * right) / done)}%) · $${cost.toFixed(4)}`);
    }
  } finally {
    rmSync(cwd, { recursive: true, force: true });
  }
  console.log("\nSee it in phx with /learning");
  return failures ? 1 : 0;
}

process.exit(await main());
