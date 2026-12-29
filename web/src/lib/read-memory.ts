import "server-only";
import { open, readdir, readFile, stat } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import type { MemoryMapData, MemoryNode } from "./graph";
import { fold } from "./format";

/** Where Claude Code keeps, per project, the conversations and the memories. */
export const PROJECTS = join(homedir(), ".claude", "projects");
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
  const files = (await readdir(join(PROJECTS, dir))).filter((f) => f.endsWith(".jsonl"));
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

export async function readMemory(): Promise<MemoryMapData> {
  const nodes: MemoryNode[] = [];
  const tree: [number, number][] = [];
  const memories: { id: number; name: string; cites: string[]; terms: Map<string, string> }[] = [];

  const projects = await readdir(PROJECTS).catch(() => []);
  for (const dir of projects.sort()) {
    const folder = join(PROJECTS, dir, "memory");
    const files = (await readdir(folder).catch(() => [])).filter((f) => f.endsWith(".md") && f !== "MEMORY.md").sort();
    if (!files.length) continue;
    const list = await readFile(join(folder, "MEMORY.md"), "utf8").catch(() => "");
    const root = nodes.length;
    const path = await folderOf(dir);
    nodes.push({ title: path === "~" ? "~ (pasta pessoal)" : path.split("/").at(-1)!, book: root, depth: 0, text: "", path });

    for (const f of files) {
      const file = join(folder, f);
      const raw = await readFile(file, "utf8");
      const [, meta = "", body = raw] = raw.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/) ?? [];
      const field = (name: string) => meta.match(new RegExp(`^\\s*${name}:\\s*(.+?)\\s*$`, "m"))?.[1]?.replace(/^(["'])(.*)\1$/, "$2");
      const name = field("name") ?? f.slice(0, -3);
      const listed = list.split("\n").find((l) => l.includes(`](${f})`));
      const id = nodes.length;
      const type = field("type");
      const common = { book: root, type, path: tilde(file) };
      nodes.push({ ...common, title: listed?.match(/\[(.+?)\]\(/)?.[1] ?? name, depth: 1, text: field("description") ?? "", changed: (await stat(file)).mtimeMs, listed: !!listed });
      tree.push([root, id]);
      for (const p of paragraphs(body)) {
        tree.push([id, nodes.length]);
        nodes.push({ ...common, ...p, depth: 2 });
      }
      memories.push({ id, name, cites: [...body.matchAll(/\[\[([^\]|#]+)/g)].map((m) => m[1]!.trim()), terms: terms(`${field("description") ?? ""} ${body.replace(/\*\*[^*\n]+:\*\*|\[\[.*?\]\]/g, " ")}`) });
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
