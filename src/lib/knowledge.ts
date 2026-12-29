/**
 * Knowledge Engine (knowledge/, Python): the user's books, searched by meaning and by words.
 *
 * Two ways in:
 * - Claude: phx starts the `library` MCP (knowledge/phx_knowledge/server.py) in every Claude session
 *   once the engine is installed (knowledge/setup.sh). Its tools only read the local index, so they
 *   are allowed without a permission card.
 * - The user: citations `library:<slug>#p<page>` in the chat are links that open the page in the
 *   reader overlay, which reads the same index directly (the `docs` and `pages` tables of
 *   knowledge/phx_knowledge/store.py are the contract).
 */
import { Database } from "bun:sqlite";
import { existsSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { cachePath } from "./paths.js";

const KNOWLEDGE_DIR = fileURLToPath(new URL("../../knowledge/", import.meta.url));
const PYTHON = join(KNOWLEDGE_DIR, ".venv", "bin", "python");

export function knowledgeIndexPath(): string {
  const dir = process.env.PHX_KNOWLEDGE_INDEX || cachePath("knowledge");
  return join(dir, "index.sqlite");
}

/** Installed (the venv exists) and indexed (the index file exists). */
export function knowledgeAvailable(): boolean {
  return existsSync(PYTHON) && existsSync(knowledgeIndexPath());
}

/** The `--mcp-config` entry for the library MCP, or undefined when the engine is not installed. */
export function knowledgeMcpServer(): { command: string; args: string[] } | undefined {
  if (!knowledgeAvailable()) return undefined;
  return { command: PYTHON, args: ["-m", "phx_knowledge.server"] };
}

export const KNOWLEDGE_ALLOWED_TOOLS = ["library_search", "library_books", "library_read"].map((t) => `mcp__library__${t}`);

export const KNOWLEDGE_PROMPT = [
  "Library: the user's own technical books are indexed (mcp__library__library_search, library_read, library_books).",
  "Consult them only when the user asks for it (the books, the library, a book or a page), or when the step of a study",
  "plan you are teaching lists pages to read. Never search them on your own for a code or design problem.",
  "When you do use them, cite each passage as library:<slug>#p<page>, exactly as the search returns it:",
  "phx turns it into a link that opens the page in its reader. Do not cite pages you did not get from the tools.",
  "The library tools are deferred: load them with ToolSearch (select:mcp__library__library_search,mcp__library__library_read,mcp__library__library_books) before the first use.",
].join("\n");

// ---- reading the index (reader overlay, links)

export interface Book {
  slug: string;
  title: string;
  author: string;
  pages: number;
}

let db: { handle: Database; path: string; mtime: number } | undefined;

function open(): Database | undefined {
  const path = knowledgeIndexPath();
  try {
    const mtime = statSync(path).mtimeMs;
    if (db && db.path === path && db.mtime === mtime) return db.handle;
    db?.handle.close();
    db = { handle: new Database(path, { readonly: true }), path, mtime };
    booksCache = undefined;
    return db.handle;
  } catch {
    return undefined;
  }
}

let booksCache: Book[] | undefined;

export function libraryBooks(): Book[] {
  const h = open();
  if (!h) return [];
  if (!booksCache) {
    try {
      booksCache = h.query("SELECT slug, title, author, pages FROM docs ORDER BY title").all() as Book[];
    } catch {
      booksCache = [];
    }
  }
  return booksCache;
}

export function libraryBook(slug: string): Book | undefined {
  return libraryBooks().find((b) => b.slug === slug);
}

/** The text of one page (1-based), or undefined when the book or page is not in the index. */
export function libraryPage(slug: string, page: number): string | undefined {
  const h = open();
  if (!h) return undefined;
  try {
    const row = h
      .query("SELECT p.text FROM pages p JOIN docs d ON d.id = p.doc_id WHERE d.slug = ? AND p.page = ?")
      .get(slug, page) as { text: string } | null;
    return row?.text;
  } catch {
    return undefined;
  }
}

export interface LibraryRef {
  slug: string;
  page: number;
  start: number;
  end: number;
}

const REF = /library:([\w.-]+)#p(\d+)/g;

/** `library:<slug>#p<page>` citations in `text` whose book is in the index. */
export function findLibraryRefs(text: string): LibraryRef[] {
  if (!text.includes("library:")) return [];
  const out: LibraryRef[] = [];
  for (const m of text.matchAll(REF)) {
    if (!libraryBook(m[1]!)) continue;
    out.push({ slug: m[1]!, page: Number(m[2]), start: m.index!, end: m.index! + m[0].length });
  }
  return out;
}
