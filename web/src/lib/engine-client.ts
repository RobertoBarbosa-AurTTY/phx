import "server-only";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, openSync } from "node:fs";
import { type IncomingMessage, request } from "node:http";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { PHX_DIR } from "./phx";

/** The engine (engine/server.ts) listens here: a file only this user can open, never a network port. */
const STATE = join(homedir(), ".local", "state", "phoenix-a");
const SOCKET = process.env.PHX_WEB_SOCKET ?? join(process.env.XDG_RUNTIME_DIR ?? STATE, "phx-web.sock");
export const ENGINE_LOG = join(STATE, "phx-web.log");

/** What Next, and a Claude Code this server may have been started from, leave in the environment: the engine's commands must not inherit it. */
const NOT_INHERITED = /^(NODE_ENV|PORT|INIT_CWD|WINDOWID|TURBOPACK.*|_*NEXT_.*|npm_.*|CLAUDECODE|CLAUDE_PID|CLAUDE_EFFORT|CLAUDE_CODE_(ENTRYPOINT|EXECPATH|MESSAGING_.*|SESSION_.*|CHILD_.*|STARTER_.*))$/;

/** There is no login and the chat runs commands: only a page of this server, open on this computer, may call. */
export function refuse(req: Request): Response | undefined {
  const host = req.headers.get("host") ?? "";
  const origin = req.headers.get("origin");
  const site = req.headers.get("sec-fetch-site");
  const local = /^(localhost|127\.0\.0\.1|\[::1\])(:\d+)?$/.test(host);
  if (local && (!origin || origin === `http://${host}`) && (!site || site === "same-origin" || site === "none")) return undefined;
  return Response.json({ error: "Only this computer can use phx." }, { status: 403 });
}

function call(path: string, options: { method?: string; body?: string; signal?: AbortSignal } = {}): Promise<IncomingMessage> {
  return new Promise((done, fail) => {
    const req = request({ socketPath: SOCKET, path, method: options.method, signal: options.signal, headers: { host: "phx" } }, done);
    req.on("error", fail);
    req.end(options.body);
  });
}
const alive = () => call("/health").then((r) => (r.resume(), r.statusCode === 200), () => false);

const shared = globalThis as typeof globalThis & { phxEngine?: Promise<void> };
async function start(): Promise<void> {
  if (await alive()) return;
  const script = join(/* turbopackIgnore: true */ process.cwd(), "engine", "server.ts");
  if (!existsSync(PHX_DIR)) throw new Error(`phx was not found in ${PHX_DIR} (set PHX_DIR).`);
  mkdirSync(dirname(ENGINE_LOG), { recursive: true });
  const log = openSync(ENGINE_LOG, "w", 0o600);
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !NOT_INHERITED.test(k))) as NodeJS.ProcessEnv;
  // It outlives this server on purpose: a restart of Next does not cut an answer in the middle.
  const engine = spawn("bun", ["run", script, SOCKET], { detached: true, stdio: ["ignore", log, log], env: { ...env, PHX_DIR } });
  let failed: string | undefined;
  engine.on("error", (e) => (failed = e.message));
  engine.on("exit", (code) => (failed ??= code ? `it ended with code ${code}` : undefined));
  engine.unref();
  for (let i = 0; i < 150; i++) {
    if (await alive()) return;
    if (failed) break;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`phx's engine did not start${failed ? `: ${failed}` : ""}. Details in ${ENGINE_LOG.replace(homedir(), "~")}`);
}

/** Calls the engine, starting it if it is not running. */
export async function engine(path: string, options?: { method?: string; body?: string; signal?: AbortSignal }): Promise<IncomingMessage> {
  shared.phxEngine ??= start().finally(() => (shared.phxEngine = undefined));
  await shared.phxEngine;
  return call(path, options);
}

/** Reads something about the folder of the tab in use. */
export async function fromEngine<T>(what: "conversations" | "agents" | "history", query = ""): Promise<T> {
  const res = await engine(`/read?what=${what}${query ? `&q=${encodeURIComponent(query)}` : ""}`);
  let text = "";
  for await (const chunk of res.setEncoding("utf8")) text += chunk;
  if (res.statusCode !== 200) throw new Error(`the engine answered ${res.statusCode} to ${what}`);
  return JSON.parse(text) as T;
}
