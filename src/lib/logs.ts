import { type ChildProcess, execFile, spawn } from "node:child_process";
import { sanitize } from "../text/segments.js";

export type Level = "error" | "warn" | "info" | "stack";

export interface LogLine {
  text: string;
  level: Level;
  /** Lines of one log entry (a message and its stack trace) share the same number. */
  block: number;
}

const MAX_LINES = 3000;

/** Names of running docker containers (empty when docker is missing or not allowed). */
export function dockerContainers(): Promise<string[]> {
  return new Promise((done) => {
    execFile("docker", ["ps", "--format", "{{.Names}}"], { timeout: 5000 }, (err, out) =>
      done(err ? [] : out.split("\n").map((s) => s.trim()).filter(Boolean)),
    );
  });
}

export function levelOf(text: string, prev?: Level): Level {
  if (/^\s+at\s|^\s+\.\.\. \d+ more|^\s*Caused by:/.test(text)) return prev === "error" || prev === "stack" ? "stack" : "info";
  const pino = text.match(/"level"\s*:\s*(\d+|"\w+")/);
  if (pino) {
    const v = pino[1]!.replace(/"/g, "");
    if (Number(v) >= 50 || /error|fatal/i.test(v)) return "error";
    if (Number(v) >= 40 || /warn/i.test(v)) return "warn";
    return "info";
  }
  if (/\b(error|err!|fatal|exception|panic|unhandled|traceback|ECONNREFUSED|ETIMEDOUT|EADDRINUSE)\b/i.test(text)) return "error";
  if (/\b(warn|warning|deprecated)\b/i.test(text)) return "warn";
  return "info";
}

/** Follows a container's logs, or any command's output, keeping the last lines. */
export class LogStream {
  lines: LogLine[] = [];
  live = false;
  /** Opened by /test: the panel shows the score and a "fix" button. */
  tests = false;
  private proc?: ChildProcess;
  private partial = "";
  private timer?: ReturnType<typeof setTimeout>;
  private blocks = 0;

  constructor(
    readonly spec: string,
    readonly isContainer: boolean,
    private readonly cwd: string,
    private readonly onChange: () => void,
  ) {}

  start(): void {
    const [cmd, args] = this.isContainer
      ? ["docker", ["logs", "-f", "--tail", "300", this.spec]]
      : ["sh", ["-c", this.spec]];
    const proc = spawn(cmd, args as string[], { cwd: this.cwd, stdio: ["ignore", "pipe", "pipe"] });
    this.proc = proc;
    this.live = true;
    const take = (chunk: Buffer) => this.push(chunk.toString("utf8"));
    proc.stdout?.on("data", take);
    proc.stderr?.on("data", take);
    proc.on("error", (err) => this.push(`[logs] ${err.message}\n`, true));
    proc.on("close", (code) => {
      this.live = false;
      if (this.partial) this.push("\n");
      this.push(`[logs] exited (code ${code ?? "?"})\n`, true);
    });
  }

  stop(): void {
    this.live = false;
    this.proc?.kill();
    this.proc = undefined;
  }

  clear(): void {
    this.lines = [];
    this.changed();
  }

  /**
   * `entry`: the text is one whole entry (a status line), so its first line starts a
   * block and the rest join it. Otherwise (process output) stack and indented lines join the
   * previous block and any other line starts a new one.
   */
  private push(text: string, entry = false): void {
    const parts = (this.partial + text).split("\n");
    this.partial = parts.pop() ?? "";
    let first = true;
    for (const raw of parts) {
      const clean = sanitize(raw.replace(/\r$/, ""));
      const prev = this.lines[this.lines.length - 1];
      const level = levelOf(clean, prev?.level);
      const joins = prev && (entry ? !first : level === "stack" || /^\s+\S/.test(clean));
      first = false;
      this.lines.push({ text: clean, level, block: joins ? prev.block : ++this.blocks });
    }
    if (this.lines.length > MAX_LINES) this.lines.splice(0, this.lines.length - MAX_LINES);
    this.changed();
  }

  private changed(): void {
    // Busy logs would otherwise re-render on every chunk.
    if (this.timer) return;
    this.timer = setTimeout(() => {
      this.timer = undefined;
      this.onChange();
    }, 120);
  }

  /** The error at `index` with the lines around it and its whole stack trace. */
  /** [start, end) of the block holding line `index`. */
  blockRange(index: number): [number, number] {
    const b = this.lines[index]?.block;
    let start = index;
    let end = index + 1;
    while (start > 0 && this.lines[start - 1]!.block === b) start--;
    while (end < this.lines.length && this.lines[end]!.block === b) end++;
    return [start, end];
  }

  excerpt(index: number): string {
    // A multi-line entry is its own excerpt; a lone line gets the lines around it.
    const [bs, be] = this.blockRange(index);
    if (be - bs > 1) return this.lines.slice(bs, be).map((l) => l.text).join("\n");
    let start = index;
    while (start > 0 && index - start < 5 && this.lines[start]!.level === "stack") start--;
    start = Math.max(0, start - 3);
    let end = index + 1;
    while (end < this.lines.length && end - index < 40 && (this.lines[end]!.level === "stack" || /^\s/.test(this.lines[end]!.text))) end++;
    return this.lines.slice(start, end).map((l) => l.text).join("\n");
  }

  lastError(): number | undefined {
    for (let i = this.lines.length - 1; i >= 0; i--) if (this.lines[i]!.level === "error") return i;
    return undefined;
  }
}
