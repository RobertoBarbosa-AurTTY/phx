import "server-only";
import { open, readdir, readFile, stat } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import type { MemoryMapData, MemoryNode } from "./graph";
import { fold } from "./format";

/** Where Claude Code keeps, per project, the conversations and the memories. */
export const PROJECTS = join(homedir(), ".claude", "projects");
/** Where phx keeps its own memory, per project (src/lib/memory.ts), which the page cannot import. Folders are named as Claude's. */
const phxMemory = () => process.env.CTUI_MEMORY || join(process.env.XDG_DATA_HOME || join(homedir(), ".local", "share"), "phoenix-a", "memory");
/** How many of phx's conversations are drawn per project: the latest ones. */
const CONVERSATIONS = 20;
export const tilde = (path: string) => (path === homedir() || path.startsWith(`${homedir()}/`) ? `~${path.slice(homedir().length)}` : path);

const STOP = new Set(
  `para pela pelo pelas pelos como mais menos quando onde porque esta este isso essa esse aquilo dele dela deles delas numa num sobre entre depois antes sempre nunca cada toda todo todas todos muito pouco
  ainda apenas mesmo mesma outro outra outros outras seja sera foram fazer feito quer pedir pediu disse data nesta neste nessa nesse usuario usar usado pode podem deve devem tambem sem com que nao uma dos das
  this that with from have when what where which will should user into only never always then than them they their there about after before memory`.split(/\s+/),
);
/** The words that say what a text is about: folded -> as written. */
function terms(text: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const w of text.match(/[\p{L}][\p{L}\d-]{3,}/gu) ?? []) if (!STOP.has(fold(w))) out.set(fold(w), out.get(fold(w)) ?? w.toLowerCase());
  return out;
}

/** The folder name loses the "/" and "." of the path, so the real one comes from a conversation. */
async function folderOf(dir: string): Promise<string> {
  const files = (await readdir(join(PROJECTS, dir)).catch(() => [])).filter((f) => f.endsWith(".jsonl"));
  for (const f of files) {
    const file = await open(join(PROJECTS, dir, f));
    try {
      const { buffer, bytesRead } = await file.read(Buffer.alloc(65_536), 0, 65_536, 0);
      const cwd = buffer.toString("utf8", 0, bytesRead).match(/"cwd":"([^"\\]+)"/)?.[1];
      if (cwd && cwd.replace(/[^a-zA-Z0-9]/g, "-") === dir) return tilde(cwd);
    } finally {
      await file.close();
    }
  }
  return dir;
}

const LABEL: [RegExp, string][] = [
  [/^\*\*why:?\*\*:?\s*/i, "Por quê"],
  [/^\*\*how to apply:?\*\*:?\s*/i, "Como aplicar"],
];
/** The paragraphs of a memory, each with a short name. */
function paragraphs(body: string): { title: string; text: string }[] {
  return body
    .split(/\n\s*\n|\n(?=\*\*[^*\n]+\*\*)/)
    .map((p) => p.trim())
    .filter(Boolean)
    .map((p) => {
      const known = LABEL.find(([start]) => start.test(p));
      const text = (known ? p.replace(known[0], "") : p).replace(/\*\*/g, "");
      const words = text.replace(/\s+/g, " ").split(" ");
      return { title: known?.[1] ?? (words.length > 6 ? `${words.slice(0, 6).join(" ")}…` : words.join(" ")), text };
    });
}

/** A memory before it is drawn. `words` is what it is compared by. */
interface Note {
  file: string;
  name: string;
  type?: string;
  title: string;
  text: string;
  listed?: boolean;
  parts: { title: string; text: string }[];
  cites: string[];
  words: string;
}

function frontmatter(raw: string) {
  const [, meta = "", body = raw] = raw.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/) ?? [];
  const field = (name: string) => meta.match(new RegExp(`^\\s*${name}:\\s*(.+?)\\s*$`, "m"))?.[1]?.replace(/^(["'])(.*)\1$/, "$2");
  return { field, body };
}

/** Claude Code's auto memory: one file per memory, listed in MEMORY.md. */
async function claudeNotes(dir: string): Promise<Note[]> {
  const folder = join(PROJECTS, dir, "memory");
  const files = (await readdir(folder).catch(() => [])).filter((f) => f.endsWith(".md") && f !== "MEMORY.md").sort();
  if (!files.length) return [];
  const list = await readFile(join(folder, "MEMORY.md"), "utf8").catch(() => "");
  return Promise.all(
    files.map(async (f) => {
      const file = join(folder, f);
      const { field, body } = frontmatter(await readFile(file, "utf8"));
      const name = field("name") ?? f.slice(0, -3);
      const listed = list.split("\n").find((l) => l.includes(`](${f})`));
      const text = field("description") ?? "";
      const cites = [...body.matchAll(/\[\[([^\]|#]+)/g)].map((m) => m[1]!.trim());
      return { file, name, type: field("type"), title: listed?.match(/\[(.+?)\]\(/)?.[1] ?? name, text, listed: !!listed, parts: paragraphs(body), cites, words: `${text} ${body}` };
    }),
  );
}

/** The sections that start with a "## " line matching `heading`, each with that line as its name. */
function sections(body: string, heading: RegExp): { title: string; text: string }[] {
  return body
    .split(new RegExp(`\n(?=## (?:${heading.source}))`))
    .filter((s) => s.startsWith("## "))
    .map((s) => {
      const [first = "", ...rest] = s.split("\n");
      return { title: first.slice(3), text: rest.join("\n").replace(/\*\*/g, "").trim() };
    });
}

/** phx's own memory: "where we stopped" and one note per conversation. `cwd` is the project's folder, when a note says it. */
async function phxNotes(dir: string): Promise<{ cwd?: string; notes: Note[] }> {
  const root = join(phxMemory(), dir);
  const notes: Note[] = [];
  let cwd: string | undefined;
  const words = (body: string) => body.replace(/^#.*$/gm, " ");

  const stateFile = join(root, "estado.md");
  const state = await readFile(stateFile, "utf8").catch(() => "");
  const parts = sections(state, /(?:Objetivo|Feito|Pendente|Decisões)\n/);
  if (parts.length) notes.push({ file: stateFile, name: `${dir}/estado`, type: "estado", title: "onde paramos", text: parts[0]!.text, parts, cites: [], words: words(state) });

  // The names start with the date the conversation began, so the order of the names is the order in time.
  const talks = (await readdir(join(root, "sessoes")).catch(() => [])).filter((f) => f.endsWith(".md")).sort().slice(-CONVERSATIONS);
  for (const f of talks) {
    const file = join(root, "sessoes", f);
    const { field, body } = frontmatter(await readFile(file, "utf8"));
    cwd ??= field("projeto");
    const [, month, day] = f.match(/^\d{4}-(\d\d)-(\d\d)/) ?? [];
    const heading = body.match(/^#\s+(.+)$/m)?.[1] ?? "(sem título)";
    const asked = body.match(/\*\*Pedido:\*\*\s*(.+)/)?.[1] ?? "";
    notes.push({ file, name: `${dir}/${f}`, type: "conversa", title: day ? `${day}/${month} · ${heading}` : heading, text: asked, parts: sections(body, /\d{4}-\d\d-\d\d /), cites: [], words: words(body) });
  }
  return { cwd, notes };
}

export async function readMemory(): Promise<MemoryMapData> {
  const nodes: MemoryNode[] = [];
  const tree: [number, number][] = [];
  const memories: { id: number; name: string; cites: string[]; terms: Map<string, string> }[] = [];

  const folders = await Promise.all([PROJECTS, phxMemory()].map((folder) => readdir(folder).catch(() => [])));
  for (const dir of [...new Set(folders.flat())].sort()) {
    const phx = await phxNotes(dir);
    const found = [...(await claudeNotes(dir)), ...phx.notes];
    if (!found.length) continue;
    const root = nodes.length;
    const path = phx.cwd ? tilde(phx.cwd) : await folderOf(dir);
    nodes.push({ title: path === "~" ? "~ (pasta pessoal)" : path.split("/").at(-1)!, book: root, depth: 0, text: "", path });

    for (const { file, name, type, title, text, listed, parts, cites, words } of found) {
      const id = nodes.length;
      const common = { book: root, type, path: tilde(file) };
      nodes.push({ ...common, title, depth: 1, text, changed: (await stat(file)).mtimeMs, listed });
      tree.push([root, id]);
      for (const p of parts) {
        tree.push([id, nodes.length]);
        nodes.push({ ...common, ...p, depth: 2 });
      }
      memories.push({ id, name, cites, terms: terms(words.replace(/\*\*[^*\n]+:\*\*|\[\[.*?\]\]/g, " ")) });
    }
  }

  // Two memories are related when one cites the other, or when they share enough words.
  const same: MemoryMapData["same"] = [];
  memories.forEach((a, i) => {
    for (const b of memories.slice(i + 1)) {
      const cited = a.cites.includes(b.name) || b.cites.includes(a.name);
      const both = [...a.terms.keys()].filter((w) => b.terms.has(w));
      const likeness = both.length / Math.sqrt(a.terms.size * b.terms.size || 1);
      if (!cited && (both.length < 3 || likeness < 0.08)) continue;
      const rare = (w: string) => memories.filter((m) => m.terms.has(w)).length;
      const why = both.sort((x, y) => rare(x) - rare(y) || y.length - x.length).slice(0, 5);
      same.push([a.id, b.id, cited ? 1 : Math.min(0.9, likeness * 3), [...(cited ? ["uma cita a outra"] : []), ...why.map((w) => a.terms.get(w)!)]]);
    }
  });
  return { nodes, tree, same };
}
