import "server-only";
import { readdir, readFile, stat } from "node:fs/promises";
import { basename, join } from "node:path";
import type { ContextMapData, ContextNode } from "./graph";
import { PROJECTS, tilde } from "./read-memory";

interface Part {
  type: string;
  text?: string;
  id?: string;
  name?: string;
  input?: Record<string, unknown>;
  tool_use_id?: string;
  content?: string | Part[];
}
interface Usage {
  input_tokens?: number;
  cache_read_input_tokens?: number;
  cache_creation_input_tokens?: number;
  output_tokens?: number;
  output_tokens_details?: { thinking_tokens?: number };
}
interface Entry {
  type: string;
  subtype?: string;
  uuid?: string;
  parentUuid?: string | null;
  cwd?: string;
  isMeta?: boolean;
  isSidechain?: boolean;
  isCompactSummary?: boolean;
  aiTitle?: string;
  customTitle?: string;
  compactMetadata?: { preservedMessages?: { allUuids?: string[] } };
  message?: { id?: string; model?: string; content: string | Part[]; usage?: Usage };
}

const KINDS = {
  base: "Base fixa",
  summary: "Resumo do que veio antes",
  asked: "Seus pedidos",
  answers: "Respostas",
  thinking: "Raciocínio",
  files: "Arquivos",
  commands: "Comandos",
  tools: "Outras ferramentas",
  notices: "Avisos do sistema",
} as const;
type Kind = keyof typeof KINDS;

/** Same rule as phx (claude/history.ts): text Claude Code adds to the user's turn. */
const injected = (text: string) => /^\s*<(command-|local-command|system-reminder|bash-|task-notification)/.test(text) || text.startsWith("[Request interrupted");
const parts = (content: string | Part[]): Part[] => (typeof content === "string" ? [{ type: "text", text: content }] : content);
const TOKEN = 3.5; // letters per token, about
const IMAGE = 1500; // tokens of an image, about
const weigh = (content: string | Part[] | undefined): number =>
  content === undefined ? 0 : parts(content).reduce((sum, p) => sum + (p.type === "image" ? IMAGE : p.type === "text" ? (p.text ?? "").length / TOKEN : JSON.stringify(p).length / TOKEN), 0);
const cut = (text: string, n: number) => {
  const line = text.replace(/\s+/g, " ").trim();
  return line.length > n ? `${line.slice(0, n).trimEnd()}…` : line;
};
const promptOf = (u: Usage) => (u.input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0);

/** What is still in the context: after the last compaction, on the branch that is alive (not what was rewound). */
function alive(entries: Entry[]): Entry[] {
  const start = entries.findLastIndex((e) => e.subtype === "compact_boundary");
  const kept = new Set(start < 0 ? [] : entries[start]!.compactMetadata?.preservedMessages?.allUuids);
  const after = entries.slice(start + 1);
  const byId = new Map(after.map((e) => [e.uuid, e]));
  const branch = new Set<string>();
  let at = after.findLast((e) => e.uuid && !e.isSidechain && e.message);
  while (at?.uuid && !branch.has(at.uuid)) {
    branch.add(at.uuid);
    at = byId.get(at.parentUuid ?? "");
  }
  // Tools called together sit on side branches: an answer comes whole, with the result of each call.
  const answers = new Set(after.filter((e) => branch.has(e.uuid!) && e.type === "assistant").map((e) => e.message?.id));
  const calls = new Set(after.filter((e) => e.message && answers.has(e.message.id)).flatMap((e) => parts(e.message!.content).map((p) => p.id)));
  return entries.filter((e, i) => {
    if (!e.message || e.isSidechain || !e.uuid) return false;
    if (kept.has(e.uuid) || (i > start && (branch.has(e.uuid) || e.isCompactSummary))) return true;
    if (i <= start) return false;
    return e.type === "assistant" ? answers.has(e.message.id) : parts(e.message.content).some((p) => p.tool_use_id && calls.has(p.tool_use_id));
  });
}

/** Results of tools are only measured, never sent: they may hold anything, even a key. */
function build(entries: Entry[], changed: number): ContextMapData | undefined {
  const measured = entries.filter((e) => e.type === "assistant" && !e.isSidechain && e.message?.usage && promptOf(e.message.usage) > 0);
  const first = measured[0];
  if (!first) return;

  const items = new Map<string, { kind: Kind; title: string; text: string; weight: number; times: number; turns: Set<string> }>();
  const add = (key: string, kind: Kind, title: string, text: string, weight: number, turn?: string) => {
    const it = items.get(key) ?? { kind, title, text, weight: 0, times: 0, turns: new Set<string>() };
    it.weight += weight;
    it.times++;
    if (turn && turn !== key) it.turns.add(turn);
    items.set(key, it);
    return key;
  };

  let turn: string | undefined;
  const calls = new Map<string, string>();
  const thought = new Set<string>();
  const live = alive(entries);
  // The summary is written after the messages it keeps, but it stands for what came before them.
  live.sort((a, b) => Number(!!b.isCompactSummary) - Number(!!a.isCompactSummary));
  for (const e of live) {
    const { id = e.uuid!, content, usage } = e.message!;
    if (e.type === "assistant") {
      const thinking = usage?.output_tokens_details?.thinking_tokens ?? 0;
      if (thinking && !thought.has(id)) {
        thought.add(id);
        add(`thinking:${turn}`, "thinking", "Raciocínio", "O que o modelo pensou antes de agir ou responder. O texto não fica salvo, só o tamanho.", thinking, turn);
      }
      for (const p of parts(content)) {
        if (p.type === "text" && p.text?.trim()) add(`answer:${e.uuid}`, "answers", cut(p.text.replace(/[*#`]/g, ""), 60), cut(p.text, 300), weigh([p]), turn);
        if (p.type !== "tool_use") continue;
        const input = p.input ?? {};
        const str = (k: string) => (typeof input[k] === "string" ? (input[k] as string) : undefined);
        const path = str("file_path") ?? str("notebook_path");
        const key = path
          ? add(`file:${path}`, "files", basename(path), tilde(path), weigh([p]), turn)
          : p.name === "Bash"
            ? add(`call:${p.id}`, "commands", cut(str("description") ?? str("command") ?? "comando", 60), cut(str("command") ?? "", 300), weigh([p]), turn)
            : add(`tool:${p.name}`, "tools", p.name!.replace(/^mcp__/, "").replaceAll("__", " · "), cut(str("description") ?? str("query") ?? str("skill") ?? "", 300), weigh([p]), turn);
        calls.set(p.id!, key);
      }
      continue;
    }
    if (e.isCompactSummary) {
      turn = add("summary", "summary", "Resumo da conversa", "A conversa ficou grande e foi compactada: isto está no lugar do que veio antes.", weigh(content));
      continue;
    }
    const said: Part[] = [];
    for (const p of parts(content)) {
      const call = p.type === "tool_result" ? items.get(calls.get(p.tool_use_id!) ?? "") : undefined;
      if (call) call.weight += weigh(p.content);
      else if (p.type === "tool_result") add("lost", "tools", "Resultados anteriores", "Resultados de chamadas que ficaram fora do resumo.", weigh(p.content), turn);
      else said.push(p);
    }
    if (!said.length) continue;
    const text = said.map((p) => p.text ?? "").join("\n").trim();
    if (e.isMeta || injected(text)) add("notices", "notices", "Avisos do Claude Code", "Textos que o Claude Code acrescenta sozinho: comandos com /, lembretes, instruções de skills.", weigh(said));
    else turn = add(`asked:${e.uuid}`, "asked", cut(text, 60) || "imagem", cut(text, 300), weigh(said));
  }

  // The first answer already carried the system prompt and the tools: that part never leaves.
  const opening = entries.slice(0, entries.indexOf(first)).reduce((sum, e) => sum + (e.message && !e.isSidechain ? weigh(e.message.content) : 0), 0);
  const base = Math.max(0, promptOf(first.message!.usage!) - opening);
  const weight = [...items.values()].reduce((sum, i) => sum + i.weight, 0);
  const last = measured.at(-1)!;
  const compacted = entries.findLastIndex((e) => e.subtype === "compact_boundary") > entries.indexOf(last);
  const total = compacted ? base + weight : promptOf(last.message!.usage!) + (last.message!.usage!.output_tokens ?? 0);
  // Letters per token vary, so the estimates are stretched to add up to the total the API counted.
  const scale = weight ? Math.max(0, total - base) / weight : 0;

  const nodes: ContextNode[] = [];
  const tree: [number, number][] = [];
  const at = new Map<string, number>();
  const biggest = Math.max(1, ...[...items.values()].map((i) => i.weight * scale));
  for (const kind of Object.keys(KINDS) as Kind[]) {
    const inside = [...items].filter(([, i]) => i.kind === kind);
    if (!inside.length && kind !== "base") continue;
    const root = nodes.length;
    const tokens = kind === "base" ? base : inside.reduce((sum, [, i]) => sum + i.weight * scale, 0);
    const text = kind === "base" ? "Instruções do sistema, descrição das ferramentas, skills e memórias. Já estava aqui antes da sua primeira mensagem e vai junto em toda resposta." : "";
    nodes.push({ title: KINDS[kind], book: root, depth: 0, tokens: Math.round(tokens), text, times: inside.length });
    for (const [key, i] of inside) {
      at.set(key, nodes.length);
      tree.push([root, nodes.length]);
      nodes.push({ title: i.title, book: root, depth: 1, tokens: Math.round(i.weight * scale), text: i.text, times: i.times, size: (i.weight * scale) / biggest });
    }
  }
  const same: ContextMapData["same"] = [...items].flatMap(([key, i]) =>
    [...i.turns].filter((t) => at.has(t)).map((t): [number, number, number, string[]] => [at.get(t)!, at.get(key)!, 0.4, []]),
  );
  const title = entries.findLast((e) => e.customTitle)?.customTitle ?? entries.findLast((e) => e.aiTitle)?.aiTitle ?? nodes.find((n) => n.depth && nodes[n.book]!.title === KINDS.asked)?.title ?? "sem título";
  const folder = tilde(entries.findLast((e) => e.cwd)?.cwd ?? "");
  return { nodes, tree, same, conversation: { title, folder, changed, tokens: Math.round(total), model: last.message!.model ?? "" } };
}

let kept: { key: string; map: ContextMapData | undefined } | undefined;

/** The conversation written to most recently, in any folder. */
export async function readContext(): Promise<ContextMapData> {
  const dirs = await readdir(PROJECTS).catch(() => []);
  const files = (
    await Promise.all(
      dirs.map(async (d) => {
        const names = (await readdir(join(PROJECTS, d)).catch(() => [])).filter((f) => f.endsWith(".jsonl"));
        return Promise.all(names.map(async (f) => ({ file: join(PROJECTS, d, f), changed: await stat(join(PROJECTS, d, f)).then((s) => s.mtimeMs, () => 0) })));
      }),
    )
  ).flat();
  for (const { file, changed } of files.sort((a, b) => b.changed - a.changed).slice(0, 10)) {
    const key = `${file}:${changed}`;
    if (kept?.key !== key) {
      const entries = (await readFile(file, "utf8")).split("\n").flatMap((line): Entry[] => {
        if (!/"(uuid|aiTitle|customTitle)":/.test(line) || line.startsWith('{"type":"api-request')) return [];
        try {
          return [JSON.parse(line)];
        } catch {
          return []; // the last line may still be being written
        }
      });
      kept = { key, map: build(entries, changed) };
    }
    if (kept.map) return kept.map;
  }
  return { nodes: [], tree: [], same: [] };
}
