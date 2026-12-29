import "server-only";
import { execFile } from "node:child_process";
import { existsSync, readdirSync, statSync } from "node:fs";
import { basename, join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { promisify } from "node:util";
import { type Book, type Heading, MARK, type Passage, WIDTHS } from "./library";
import { fromPhx, PHX_DIR } from "./phx";

const run = promisify(execFile);
const PYTHON = join(PHX_DIR, "knowledge", ".venv", "bin", "python");
const script = () => join(process.cwd(), "scripts", "library.py");

let path: Promise<string> | undefined;
let open: { db: DatabaseSync; mtime: number } | undefined;

/** The index phx reads too (knowledge/phx_knowledge/store.py), read-only. undefined = nothing indexed yet. */
async function index(): Promise<DatabaseSync | undefined> {
  path ??= fromPhx<string>(["lib/knowledge.ts"], "m.knowledgeIndexPath()");
  const file = await path.catch((error) => {
    path = undefined; // tried again next time
    throw error;
  });
  const mtime = statSync(/* turbopackIgnore: true */ file, { throwIfNoEntry: false })?.mtimeMs;
  if (!mtime) return;
  if (open?.mtime !== mtime) {
    open?.db.close();
    open = { db: new DatabaseSync(file, { readOnly: true }), mtime };
  }
  return open.db;
}

interface Doc {
  id: number;
  slug: string;
  title: string;
  author: string;
  pages: number;
  sha: string;
  path: string;
}
/** PDFs of the course, in livros/ beside this project: read straight from the file, so phx's index and library stay as they are. */
const COURSE = process.env.PHX_WEB_BOOKS ?? join(/* turbopackIgnore: true */ process.cwd(), "..", "livros");
/** The same book may be written another way in phx's library: capitals, spaces. */
const plain = (name: string) => name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const course = new Map<string, Promise<Doc | undefined>>();
async function courseBooks(): Promise<Doc[]> {
  const files = existsSync(/* turbopackIgnore: true */ COURSE) ? readdirSync(/* turbopackIgnore: true */ COURSE).filter((f) => f.toLowerCase().endsWith(".pdf")) : [];
  const docs = files.map((name) => {
    const path = join(/* turbopackIgnore: true */ COURSE, name);
    const { size, mtimeMs } = statSync(/* turbopackIgnore: true */ path);
    const sha = `c${size.toString(16)}${Math.round(mtimeMs).toString(16)}`;
    const key = `${path}:${sha}`;
    if (!course.has(key))
      course.set(
        key,
        run(PYTHON, [script(), "info", path], { timeout: 20_000 }).then(
          ({ stdout }) => {
            const info = JSON.parse(stdout) as { title: string; author: string; pages: number };
            const slug = plain(basename(name).slice(0, -4));
            return { id: -1, slug, title: info.title || slug, author: info.author, pages: info.pages, sha, path };
          },
          (error) => {
            console.error(`course book ${name}:`, error);
            course.delete(key);
            return undefined;
          },
        ),
      );
    return course.get(key)!;
  });
  return (await Promise.all(docs)).filter((d) => d !== undefined);
}
const hasPdf = (d: Doc) => d.path.endsWith(".pdf") && existsSync(/* turbopackIgnore: true */ d.path);
const find = async (slug: string) =>
  ((await index())?.prepare("SELECT * FROM docs WHERE slug = ?").get(slug) as Doc | undefined) ?? (await courseBooks()).find((d) => d.slug === slug);

export async function listBooks(): Promise<Book[]> {
  const docs = ((await index())?.prepare("SELECT * FROM docs ORDER BY title").all() ?? []) as unknown as Doc[];
  const more = (await courseBooks()).filter((c) => !docs.some((d) => plain(d.slug) === c.slug));
  return [...docs, ...more].sort((a, b) => a.title.localeCompare(b.title)).map((d) => ({ slug: d.slug, title: d.title, author: d.author, pages: d.pages, version: d.sha.slice(0, 12), pdf: hasPdf(d) }));
}

export async function readToc(slug: string): Promise<Heading[] | undefined> {
  const doc = await find(slug);
  if (!doc) return;
  if (!hasPdf(doc)) return [];
  const { stdout } = await run(PYTHON, [script(), "toc", doc.path], { timeout: 20_000, maxBuffer: 8 << 20 });
  return (JSON.parse(stdout) as [number, string, number][]).map(([depth, title, page]) => ({ depth, title, page }));
}

export async function readText(slug: string, page: number): Promise<string | undefined> {
  const row = (await index())?.prepare("SELECT p.text FROM pages p JOIN docs d ON d.id = p.doc_id WHERE d.slug = ? AND p.page = ?").get(slug, page);
  if (row) return row.text as string;
  const doc = (await courseBooks()).find((d) => d.slug === slug);
  if (!doc || page < 1 || page > doc.pages) return;
  return (await run(PYTHON, [script(), "text", doc.path, String(page)], { timeout: 20_000, maxBuffer: 4 << 20 })).stdout;
}

/** The latest pages drawn, so turning back is instant. */
const drawn = new Map<string, Promise<Buffer>>();
const KEEP = 60;
let drawing = 0;
const queue: (() => void)[] = [];

/** The page as it is in the PDF, as a WebP image. */
export async function drawPage(slug: string, page: number, size: keyof typeof WIDTHS): Promise<Buffer | undefined> {
  const doc = await find(slug);
  if (!doc || page < 1 || page > doc.pages || !hasPdf(doc)) return;
  const key = `${doc.sha}:${page}:${size}`;
  let image = drawn.get(key);
  drawn.delete(key); // back to the end: the oldest is the first to go
  image ??= (async () => {
    // A key held down asks for many pages: at most three are drawn at a time.
    if (drawing >= 3) await new Promise<void>((go) => queue.push(go));
    else drawing++;
    try {
      return (await run(PYTHON, [script(), "page", doc.path, String(page), String(WIDTHS[size])], { encoding: "buffer", timeout: 20_000, maxBuffer: 32 << 20 })).stdout;
    } finally {
      const next = queue.shift();
      if (next) next();
      else drawing--;
    }
  })();
  drawn.set(key, image);
  image.catch(() => drawn.delete(key));
  if (drawn.size > KEEP) drawn.delete(drawn.keys().next().value!);
  return image;
}

/** By words, straight from the index: instant. All the words first; any of them when no passage has all. */
export async function searchWords(query: string, slug?: string): Promise<Passage[]> {
  const db = await index();
  const words = (query.match(/[\p{L}\p{N}_]+/gu) ?? []).slice(0, 12);
  if (!db || !words.length) return [];
  // Quoted, so nothing typed is read as FTS5 syntax; the last one may still be being typed.
  const terms = words.map((w, i) => `"${w}"${i === words.length - 1 ? "*" : ""}`);
  const search = db.prepare(
    `SELECT d.slug, c.page, snippet(chunks_fts, 0, '${MARK[0]}', '${MARK[1]}', '…', 26) AS text
     FROM chunks_fts JOIN chunks c ON c.id = chunks_fts.rowid JOIN docs d ON d.id = c.doc_id
     WHERE chunks_fts MATCH ? AND (? IS NULL OR d.slug = ?) ORDER BY bm25(chunks_fts) LIMIT 60`,
  );
  const ask = (match: string) => search.all(match, slug ?? null, slug ?? null) as unknown as Passage[];
  let found = ask(terms.join(" "));
  if (!found.length && terms.length > 1) found = ask(terms.join(" OR "));
  const seen = new Set<string>();
  return found.flatMap(({ slug, page, text }) => (seen.has(`${slug}:${page}`) ? [] : (seen.add(`${slug}:${page}`), [{ slug, page, text }]))).slice(0, 30);
}

let busy: Promise<unknown> = Promise.resolve();
/** The model takes over 1 GB of memory: everything that loads it waits its turn here. */
export function modelTurn<T>(work: () => Promise<T>): Promise<T> {
  const mine = busy.then(work);
  busy = mine.catch(() => {});
  return mine;
}

/**
 * By meaning, with phx's own search: about 4 seconds, most of them loading the model. Without its second
 * model (the reranker), which takes 20 seconds of every core. One at a time (modelTurn).
 */
export function searchMeaning(query: string, slug: string | undefined, signal: AbortSignal): Promise<Passage[]> {
  return modelTurn(async () => {
    signal.throwIfAborted();
    const args = ["-m", "phx_knowledge.cli", "search", "--json", "--no-rerank", "-k", "10", ...(slug ? ["--book", slug] : []), "--", query];
    const { stdout } = await run(PYTHON, args, { cwd: PHX_DIR, timeout: 60_000, maxBuffer: 8 << 20, signal });
    return (JSON.parse(stdout) as Passage[]).map(({ slug, page, text }) => ({ slug, page, text: text.length > 240 ? `${text.slice(0, 240).trimEnd()}…` : text }));
  });
}
