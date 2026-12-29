/**
 * End-to-end harness: runs the real phx in a detached tmux pane, with a fake `claude`
 * (e2e/fake-claude.py) first in PATH and HOME, config, state and tickets in a temp folder,
 * so nothing touches the real account, config or Claude sessions. `notify-send` and `xdotool` are
 * fake too: the tests notify nobody.
 *
 * Gotchas this works around:
 * - tmux starts the user's shell, which may reset PATH: the command sets it with `env`.
 * - A tmux server ends with its last session, and one opened at that moment is lost, with an empty
 *   screen: the server here is told to stay.
 * - Keys sent back to back arrive as one chunk (Escape then "/" becomes meta+/): every
 *   key is followed by a short pause.
 */
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const ROOT = resolve(import.meta.dir, "..");
const MAIN = join(ROOT, "src/main.tsx");
const BUNFIG = join(ROOT, "mcp/bunfig.toml");
const FAKE = join(ROOT, "e2e/fake-claude.py");

let counter = 0;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** A tmux server of this run alone, without the user's tmux.conf. */
const SERVER = ["tmux", "-L", `phx-e2e-${process.pid}`, "-f", "/dev/null"];
let started = false;
function tmux(...args: string[]): string {
  if (!started) {
    started = true;
    Bun.spawnSync([...SERVER, "start-server", ";", "set-option", "-s", "exit-empty", "off"]);
  }
  const p = Bun.spawnSync([...SERVER, ...args], { stdout: "pipe", stderr: "pipe" });
  if (p.exitCode && args[0] === "new-session") throw new Error(`tmux did not start: ${p.stderr}`);
  return p.stdout.toString();
}

/** For the end of the run: `bun test` ends without the process's "exit" event. */
export function stopTmux() {
  if (!started) return;
  const socket = tmux("display-message", "-p", "#{socket_path}").trim();
  Bun.spawnSync([...SERVER, "kill-server"]);
  if (socket) rmSync(socket, { force: true });
}

/** The newest Electron of the system, as scripts/phx-web picks it. */
export function electronPath(): string | undefined {
  const names = (process.env.PATH ?? "").split(":").flatMap((d) => (existsSync(d) ? readdirSync(d) : [])).filter((f) => /^electron\d*$/.test(f));
  const best = names.sort((a, b) => Number(a.slice(8) || 0) - Number(b.slice(8) || 0)).at(-1);
  return process.env.PHX_WEB_ELECTRON ?? (best && (Bun.which(best) ?? undefined));
}

/** The folders of one test: a fake home, phx config/state, and the project phx opens. */
export interface Env {
  root: string;
  home: string;
  config: string;
  project: string;
  log: string;
}

/** `base`: phx leaves conversations of /tmp out of the history; a test about it needs another folder. */
export function makeEnv(base = tmpdir()): Env {
  const root = mkdtempSync(join(base, "phx-e2e-"));
  const env: Env = {
    root,
    home: join(root, "home"),
    config: join(root, "config"),
    project: join(root, "project"),
    log: join(root, "fake.jsonl"),
  };
  for (const dir of [env.home, env.config, env.project, join(root, "state"), join(root, "tickets"), join(root, "bin")]) mkdirSync(dir, { recursive: true });
  copyFileSync(FAKE, join(root, "bin/claude"));
  chmodSync(join(root, "bin/claude"), 0o755);
  // The real ones would fill the user's desktop with the notifications of the tests.
  for (const tool of ["notify-send", "xdotool"]) writeFileSync(join(root, "bin", tool), `#!/bin/sh\necho "$@" >> "$(dirname "$0")/${tool}.log"\n`, { mode: 0o755 });
  return env;
}

export function removeEnv(env: Env) {
  rmSync(env.root, { recursive: true, force: true });
}

/** phx's config.json in this env ({} before the first save). */
export function readConfig(env: Env): Record<string, any> {
  const file = join(env.config, "phoenix-a/config.json");
  return existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
}

export function writeConfig(env: Env, config: object) {
  mkdirSync(join(env.config, "phoenix-a"), { recursive: true });
  writeFileSync(join(env.config, "phoenix-a/config.json"), JSON.stringify(config));
}

/** What the fake claude received, one entry per line of its log. */
export function fakeLog(env: Env): Record<string, any>[] {
  if (!existsSync(env.log)) return [];
  return readFileSync(env.log, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
}

/**
 * A long saved conversation that the tab reopens at start. A big chat makes every render slow,
 * which is what exposes timing bugs (the queue once stalled only then).
 */
export function seedConversation(env: Env, turns: number, sessionId = "00000000-0000-4000-8000-000000000001") {
  const dir = join(env.home, ".claude/projects", env.project.replace(/[^a-zA-Z0-9]/g, "-"));
  mkdirSync(dir, { recursive: true });
  const lines: string[] = [];
  for (let i = 0; i < turns; i++) {
    lines.push(JSON.stringify({ type: "user", cwd: env.project, message: { role: "user", content: `old question ${i} ${"lorem ipsum ".repeat(20)}` } }));
    const text = `old answer ${i}\n\n\`\`\`ts\nconst x = ${i};\n\`\`\`\n| a | b |\n|---|---|\n| 1 | 2 |\n${"long text ".repeat(40)}`;
    lines.push(JSON.stringify({ type: "assistant", message: { id: `old-${i}`, role: "assistant", content: [{ type: "text", text }] } }));
  }
  writeFileSync(join(dir, `${sessionId}.jsonl`), lines.join("\n") + "\n");
  const own = join(env.root, "data/phoenix-a/memory", env.project.replace(/[^a-zA-Z0-9]/g, "-"), "conversas");
  mkdirSync(own, { recursive: true });
  const said = lines.map((l) => JSON.parse(l)).map((e) => ({ role: e.type, text: typeof e.message.content === "string" ? e.message.content : e.message.content[0].text }));
  writeFileSync(join(own, `${sessionId}.jsonl`), [{ id: sessionId, cwd: env.project, model: "sonnet" }, ...said].map((x) => JSON.stringify(x)).join("\n") + "\n");
  writeConfig(env, { tabs: [env.project], tabSessions: { [env.project]: sessionId } });
}

export const sentMessages = (env: Env) => fakeLog(env).flatMap((e) => (typeof e.user === "string" ? [e.user] : []));

export class Phx {
  readonly name = `phx-e2e-${process.pid}-${++counter}`;
  constructor(readonly env: Env) {}

  /** Starts phx on the env's project and waits for the empty input box. */
  async start(): Promise<this> {
    const e = this.env;
    const vars = [
      `HOME=${e.home}`,
      `XDG_CONFIG_HOME=${e.config}`,
      `XDG_STATE_HOME=${join(e.root, "state")}`,
      `XDG_DATA_HOME=${join(e.root, "data")}`,
      `CTUI_TICKETS=${join(e.root, "tickets")}`,
      `CTUI_STUDY=${join(e.root, "study")}`,
      `FAKE_LOG=${e.log}`,
      `PATH=${join(e.root, "bin")}:${process.env.PATH}`,
    ];
    const command = ["env", ...vars.map(shellQuote), shellQuote(process.execPath), shellQuote(`--config=${BUNFIG}`), "run", shellQuote(MAIN), shellQuote(e.project)].join(" ");
    tmux("new-session", "-d", "-s", this.name, "-x", "140", "-y", "40", "-c", e.project, command);
    await this.waitFor(/something…/, 15_000);
    return this;
  }

  /** Closes phx the hard way, like a closed terminal: no chance to save anything on exit. */
  kill() {
    tmux("kill-session", "-t", this.name);
  }

  screen(): string {
    return tmux("capture-pane", "-p", "-t", this.name);
  }

  /** Types text into the input (no Enter). */
  async type(text: string) {
    tmux("send-keys", "-t", this.name, "-l", text);
    await sleep(200);
  }

  /** Sends keys as they are, without a pause: "\r" is Enter. */
  raw(keys: string) {
    tmux("send-keys", "-t", this.name, "-l", keys);
  }

  async key(name: string) {
    tmux("send-keys", "-t", this.name, name);
    await sleep(250);
  }

  /** Types a message and presses Enter. */
  async send(text: string) {
    await this.type(text);
    await this.key("Enter");
  }

  /** Waits until the screen matches; throws with the last screen when it does not. */
  async waitFor(pattern: RegExp | string, timeout = 10_000): Promise<string> {
    const test = (s: string) => (typeof pattern === "string" ? s.includes(pattern) : pattern.test(s));
    const end = Date.now() + timeout;
    let last = "";
    while (Date.now() < end) {
      last = this.screen();
      if (test(last)) return last;
      await sleep(100);
    }
    throw new Error(`screen never showed ${pattern}:\n${last}`);
  }

  /** Waits for any condition (fake log, config file…). */
  async until(check: () => boolean, what: string, timeout = 10_000) {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      if (check()) return;
      await sleep(100);
    }
    throw new Error(`timed out waiting for ${what}\n${this.screen()}`);
  }

  /** The tab is idle: no "esc to cancel" in the status line. */
  idle(): Promise<void> {
    return this.until(() => !this.screen().includes("esc to cancel"), "the tab to finish", 15_000);
  }
}

function shellQuote(s: string): string {
  return `'${s.replaceAll("'", `'\\''`)}'`;
}
