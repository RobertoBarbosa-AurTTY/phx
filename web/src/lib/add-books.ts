/**
 * Adding books to phx's library and indexing them with phx's own indexer (knowledge/phx_knowledge).
 * Server only, with no Next in it, so a script can run it against a library of its own.
 */
import { execFile, spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { promisify } from "node:util";

const run = promisify(execFile);
const PHX = process.env.PHX_DIR ?? join(homedir(), "phoenix-a");
const PYTHON = join(PHX, "knowledge", ".venv", "bin", "python");
const LIBRARY = process.env.PHX_LIBRARY ?? join(PHX, "library");
const INDEX = join(process.env.PHX_KNOWLEDGE_INDEX ?? join(process.env.XDG_CACHE_HOME ?? join(homedir(), ".cache"), "phoenix-a", "knowledge"), "index.sqlite");
const STAGING = join(tmpdir(), `phx-web-books-${process.getuid?.() ?? ""}`);

export const MAX_BYTES = 300 * 1024 * 1024;

export interface Staged {
  id: string;
  file: string;
  title: string;
  author: string;
  pages: number;
}
export interface Job {
  file: string;
  title: string;
  /** "pending": in the library's folder, not indexed and not waiting (added by hand, or the server restarted). */
  state: "pending" | "waiting" | "indexing" | "done" | "error";
  done?: number;
  total?: number;
  message?: string;
}
export class Refused extends Error {}

const slugOf = (name: string) => name.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/\.pdf$/, "").replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 80) || "livro";
const sha = (data: Buffer) => createHash("sha256").update(data).digest("hex");
const pdfs = () => (existsSync(LIBRARY) ? readdirSync(LIBRARY).filter((f) => f.toLowerCase().endsWith(".pdf")) : []);
const stagedPath = (id: string) => {
  if (!/^[0-9a-f-]{36}$/.test(id)) throw new Refused("Envio desconhecido.");
  return join(STAGING, `${id}.pdf`);
};

/** Keeps the upload aside and reads what the PDF says about itself, for the person to check. */
export async function stage(data: Buffer, name: string): Promise<Staged> {
  if (data.length > MAX_BYTES) throw new Refused("O PDF passa de 300 MB.");
  if (data.subarray(0, 5).toString() !== "%PDF-") throw new Refused("Esse arquivo não é um PDF.");
  const hash = sha(data);
  const same = pdfs().find((f) => statSync(join(LIBRARY, f)).size === data.length && sha(readFileSync(join(LIBRARY, f))) === hash);
  if (same) throw new Refused(`Esse livro já está na biblioteca (${same}).`);
  mkdirSync(STAGING, { recursive: true, mode: 0o700 });
  const id = randomUUID();
  writeFileSync(stagedPath(id), data);
  try {
    const { stdout } = await run(PYTHON, [join(process.cwd(), "scripts", "library.py"), "info", stagedPath(id)], { timeout: 30_000 });
    const info = JSON.parse(stdout) as { title: string; author: string; pages: number };
    let file = `${slugOf(name)}.pdf`;
    for (let n = 2; existsSync(join(LIBRARY, file)); n++) file = `${slugOf(name)}-${n}.pdf`;
    return { id, file, title: info.title || name.replace(/\.pdf$/i, ""), author: info.author ?? "", pages: info.pages };
  } catch (error) {
    rmSync(stagedPath(id), { force: true });
    console.error("book info:", error);
    throw new Refused("Não consegui abrir esse PDF.");
  }
}
export const discard = (id: string) => rmSync(stagedPath(id), { force: true });

/** catalog.json keeps one book per line, so adding one changes one line in git. */
function catalog(file: string, entry: { title: string; author: string }) {
  const path = join(LIBRARY, "catalog.json");
  const all = existsSync(path) ? (JSON.parse(readFileSync(path, "utf8")) as Record<string, unknown>) : {};
  all[file] = entry;
  writeFileSync(`${path}.tmp`, `{\n${Object.entries(all).map(([k, v]) => `  ${JSON.stringify(k)}: ${JSON.stringify(v)}`).join(",\n")}\n}\n`);
  renameSync(`${path}.tmp`, path);
}

export function add(id: string, file: string, title: string, author: string) {
  if (file !== `${slugOf(file)}.pdf`) throw new Refused("Nome de arquivo inválido.");
  if (!title.trim()) throw new Refused("Falta o título.");
  const from = stagedPath(id);
  if (!existsSync(from)) throw new Refused("O envio se perdeu. Escolha o PDF de novo.");
  if (existsSync(join(LIBRARY, file))) throw new Refused("Já existe um livro com esse nome.");
  mkdirSync(LIBRARY, { recursive: true });
  writeFileSync(join(LIBRARY, file), readFileSync(from), { flag: "wx" });
  rmSync(from, { force: true });
  catalog(file, { title: title.trim(), author: author.trim() });
  queue.jobs.set(file, { file, title: title.trim(), state: "waiting" });
  index();
}

// ---- one indexer at a time, kept across reloads of the server's code
const shared = globalThis as typeof globalThis & { phxBooks?: { jobs: Map<string, Job>; running: boolean; again: boolean } };
const queue = (shared.phxBooks ??= { jobs: new Map(), running: false, again: false });

function indexed(): Map<string, number> {
  if (!existsSync(INDEX)) return new Map();
  const db = new DatabaseSync(INDEX, { readOnly: true });
  try {
    const rows = db.prepare("SELECT d.slug, count(c.doc_id) AS chunks FROM docs d LEFT JOIN chunks c ON c.doc_id = d.id GROUP BY d.id").all() as { slug: string; chunks: number }[];
    return new Map(rows.map((r) => [r.slug, r.chunks]));
  } finally {
    db.close();
  }
}

export function jobs(): Job[] {
  const inIndex = indexed();
  const pending = pdfs()
    .filter((f) => !queue.jobs.has(f) && !inIndex.has(f.slice(0, -4)))
    .map((file): Job => ({ file, title: file.slice(0, -4), state: "pending" }));
  return [...queue.jobs.values(), ...pending];
}

/** Runs phx's indexer: it takes every new or changed book, and one run at a time. */
export function index() {
  for (const job of jobs()) if (job.state === "pending" || job.state === "error") queue.jobs.set(job.file, { ...job, state: "waiting", message: undefined });
  if (queue.running) {
    queue.again = true;
    return;
  }
  queue.running = true;
  // nice: the computer stays usable while it works
  const child = spawn("nice", ["-n", "10", PYTHON, "-m", "phx_knowledge.cli", "index"], { cwd: join(PHX, "knowledge"), stdio: ["ignore", "ignore", "pipe"] });
  let current: Job | undefined;
  let tail = "";
  let rest = "";
  const read = (line: string) => {
    tail = `${tail}${line}\n`.slice(-2000);
    const started = /^indexing (.+)$/.exec(line);
    if (started) {
      current = queue.jobs.get(started[1]!);
      if (current) current.state = "indexing";
    }
    const progress = /: (\d+)\/(\d+) chunks/.exec(line);
    if (progress && current) Object.assign(current, { done: Number(progress[1]), total: Number(progress[2]) });
  };
  child.stderr.setEncoding("utf8").on("data", (data: string) => {
    const lines = (rest + data).split("\n");
    rest = lines.pop()!;
    lines.forEach(read);
  });
  const finish = (failed: boolean) => {
    if (!queue.running) return;
    queue.running = false;
    const inIndex = indexed();
    for (const job of queue.jobs.values()) {
      if (job.state === "done") continue;
      const chunks = inIndex.get(job.file.slice(0, -4));
      if (chunks !== undefined) Object.assign(job, { state: "done", message: chunks ? undefined : "sem texto (PDF de imagens?): abre para ler, mas não entra na busca" });
      else if (failed || !queue.again) Object.assign(job, { state: "error", message: "a indexação falhou: veja o log do phx-web" });
    }
    if (failed) console.error("indexing books:", tail);
    const again = queue.again;
    queue.again = false;
    if (again && !failed) index();
  };
  child.on("error", (error) => {
    tail += error.message;
    finish(true);
  });
  child.on("close", (code) => finish(code !== 0));
}

/** A finished job leaves the list once the page has shown it. */
export function dismiss(file: string) {
  const state = queue.jobs.get(file)?.state;
  if (state === "done" || state === "error") queue.jobs.delete(file);
}
