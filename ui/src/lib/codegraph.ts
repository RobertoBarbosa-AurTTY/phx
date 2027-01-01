/** The graph of the code (`crates/codegraph`), and how the page groups and places it. What a change reaches is asked to phx. */
export type Role = "module" | "component" | "test";
export const KINDS = ["function", "variable", "component", "interface", "type", "enum", "class", "method", "struct", "trait", "module"] as const;
export type Kind = (typeof KINDS)[number];

export interface CodeSymbol {
  /** A method has the name of its type before it: `Cart.total`. */
  name: string;
  kind: Kind;
  line: number;
  column: number;
  exported: boolean;
}
export interface CodeFile {
  path: string;
  /** The folder of its package.json, Cargo.toml, go.mod or pyproject.toml; empty for that of the project. */
  package: string;
  role: Role;
  lines: number;
  symbols: CodeSymbol[];
  problem: string | null;
  changed: number;
}
/** `from` imports `to`, or names what is in it: places in `files`. */
export interface Edge {
  from: number;
  to: number;
  line: number;
  type_only: boolean;
  names: string[];
}
/** In the file `from`, the symbol `by` (empty: none) calls `name`, of the file `to`. */
export interface Call {
  from: number;
  by: string;
  to: number;
  name: string;
  line: number;
}
export interface Cycle {
  files: number[];
  path: number[];
  runtime: boolean;
}
export interface Index {
  files: CodeFile[];
  edges: Edge[];
  /** Those that the names tell: one through a value (`x.go()`) is not here. */
  calls: Call[];
  cycles: Cycle[];
  unresolved: { file: number; import: string; line: number }[];
  parsed: number;
  at: number;
}
export interface Reached {
  file: number;
  steps: number;
  via: number;
  line: number;
}
export interface Impact {
  reached: Reached[];
  answer: unknown;
}

/** The part of the graph that is on the screen: one package, or all. Places stay those of the whole index. */
export interface Scope {
  /** Every package: a name alone would not say of which. */
  whole: boolean;
  files: number[];
  edges: Edge[];
  cycles: Cycle[];
  uses: Map<number, Edge[]>;
  usedBy: Map<number, Edge[]>;
  /** The files in a cycle. */
  inCycle: Set<number>;
}
const group = <T>(all: T[], key: (one: T) => number) => {
  const groups = new Map<number, T[]>();
  for (const one of all) {
    const list = groups.get(key(one));
    if (list) list.push(one);
    else groups.set(key(one), [one]);
  }
  return groups;
};
/** `pack`: undefined = the whole project. */
export function scopeOf(index: Index, pack: string | undefined): Scope {
  const files = index.files.flatMap((f, i) => (pack === undefined || f.package === pack ? [i] : []));
  const inside = new Set(files);
  const edges = index.edges.filter((e) => inside.has(e.from) && inside.has(e.to));
  const cycles = index.cycles.filter((c) => c.files.some((f) => inside.has(f)));
  // Who uses a file counts even from another package: a change reaches it too.
  return { whole: pack === undefined, files, edges, cycles, uses: group(index.edges, (e) => e.from), usedBy: group(index.edges, (e) => e.to), inCycle: new Set(cycles.flatMap((c) => c.files)) };
}

export const packagesOf = (index: Index) => [...new Set(index.files.map((f) => f.package))].sort();
/** Where the work is: the package of the file that changed last. */
export function latestPackage(index: Index): string | undefined {
  let last: CodeFile | undefined;
  for (const f of index.files) if (!last || f.changed > last.changed) last = f;
  return last?.package;
}
/** Where to start: the module that most files use. */
export function mostUsed(index: Index, scope: Scope): number | undefined {
  const count = (i: number) => scope.usedBy.get(i)?.length ?? 0;
  const best = (of: number[]) => of.reduce<number | undefined>((top, i) => (top === undefined || count(i) > count(top) ? i : top), undefined);
  return best(scope.files.filter((i) => index.files[i]!.role === "module")) ?? best(scope.files);
}

export const baseName = (path: string) => path.slice(path.lastIndexOf("/") + 1);
export const folderOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf("/")));
/** From its package. */
export const inPackage = (file: CodeFile) => (file.package ? file.path.slice(file.package.length + 1) : file.path);
/** As it is read: `src/` says nothing when everything is in it. */
export const shortPath = (file: CodeFile) => inPackage(file).replace(/^src\/(?=.)/, "");
export const nameIn = (scope: Scope, file: CodeFile) => (scope.whole ? file.path : shortPath(file));

// ---- the drawing
export const PILL = { w: 178, h: 21, row: 24 };
const GAP = 133;
const HEAD = 26;
const FOOT = 6;
const BETWEEN = 12;
const PAD = 9;
/** Rows of a box; a bigger folder goes on in another. */
const ROWS = 40;
export interface Box {
  name: string;
  count: number;
  x: number;
  y: number;
  h: number;
}
export interface Placed {
  boxes: Box[];
  at: Map<number, { x: number; y: number; column: number }>;
  columns: number;
  width: number;
  height: number;
}

/** A box for each folder, in columns: who uses on the left, and on the right what at least half of the folders use. */
export function place(index: Index, files: number[], edges: Edge[], used: (file: number) => number, whole = false): Placed {
  const folder = (i: number) => {
    const f = index.files[i]!;
    return whole ? folderOf(f.path) || "." : folderOf(shortPath(f)) || (inPackage(f).startsWith("src/") ? "src" : ".");
  };
  const folders = new Map<string, number[]>();
  for (const i of files) folders.set(folder(i), [...(folders.get(folder(i)) ?? []), i]);
  const users = new Map<string, Set<string>>();
  for (const e of edges) {
    const [from, to] = [folder(e.from), folder(e.to)];
    if (from !== to) users.set(to, (users.get(to) ?? new Set()).add(from));
  }
  const half = Math.max(2, (folders.size - 1) / 2);
  const shared = (name: string) => {
    const count = users.get(name)?.size ?? 0;
    return count >= half ? count : 0;
  };
  // The files that are in no folder of their own come first.
  const loose = (name: string) => (name === "." ? 0 : name === "src" ? 1 : 2);
  const names = [...folders.keys()].sort((a, b) => shared(a) - shared(b) || loose(a) - loose(b) || (a < b ? -1 : 1));

  const parts = names.flatMap((name) => {
    const all = folders.get(name)!.sort((a, b) => used(b) - used(a) || (index.files[a]!.path < index.files[b]!.path ? -1 : 1));
    const pieces = Math.ceil(all.length / ROWS);
    return Array.from({ length: pieces }, (_, n) => {
      const rows = all.slice(n * ROWS, (n + 1) * ROWS);
      return { name: pieces > 1 ? `${name} (${n + 1}/${pieces})` : name, rows, h: HEAD + rows.length * PILL.row + FOOT };
    });
  });
  const total = parts.reduce((sum, p) => sum + p.h + BETWEEN, 0);
  // As tall as makes the whole a little wider than tall, like the window.
  const tallest = Math.max(0, ...parts.map((p) => p.h), Math.sqrt((total * (PILL.w + GAP)) / 1.1));
  const columns: { parts: typeof parts; h: number }[] = [];
  for (const part of parts) {
    const last = columns.at(-1);
    if (last && last.h + BETWEEN + part.h <= tallest) {
      last.parts.push(part);
      last.h += BETWEEN + part.h;
    } else columns.push({ parts: [part], h: part.h });
  }
  const height = Math.max(0, ...columns.map((c) => c.h));
  const placed: Placed = { boxes: [], at: new Map(), columns: columns.length, width: Math.max(0, columns.length * (PILL.w + GAP) - GAP) + PAD * 2, height };
  columns.forEach((column, c) => {
    const x = PAD + c * (PILL.w + GAP);
    let y = (height - column.h) / 2;
    for (const part of column.parts) {
      placed.boxes.push({ name: part.name === "." ? baseName(index.files[part.rows[0]!]!.package) || "." : part.name, count: part.rows.length, x: x - PAD, y, h: part.h });
      part.rows.forEach((i, row) => placed.at.set(i, { x, y: y + HEAD + row * PILL.row, column: c }));
      y += part.h + BETWEEN;
    }
  });
  return placed;
}

/** The line of an import, from side to side; in the same column it goes around. */
export function lineOf(placed: Placed, from: number, to: number): string | undefined {
  const [a, z] = [placed.at.get(from), placed.at.get(to)];
  if (!a || !z) return;
  const [y1, y2] = [a.y + PILL.h / 2, z.y + PILL.h / 2];
  if (a.column === z.column) {
    const last = a.column === placed.columns - 1 && a.column > 0;
    const x = last ? a.x : a.x + PILL.w;
    const out = x + (last ? -1 : 1) * (30 + Math.min(40, Math.abs(y1 - y2) / 8));
    return `M${x} ${y1}C${out} ${y1} ${out} ${y2} ${x} ${y2}`;
  }
  const right = a.column < z.column;
  const [x1, x2] = right ? [a.x + PILL.w, z.x] : [a.x, z.x + PILL.w];
  const middle = (x1 + x2) / 2;
  return `M${x1} ${y1}C${middle} ${y1} ${middle} ${y2} ${x2} ${y2}`;
}

/** The changed file in the first column and, in the next ones, what it reaches at each step. */
export function placeImpact(index: Index, changed: number, reached: Reached[]) {
  const steps: number[][] = [[changed]];
  for (const r of reached) (steps[r.steps] ??= []).push(r.file);
  const path = (i: number) => index.files[i]!.path;
  const key = (i: number) => folderOf(path(i)) + "/ " + baseName(path(i));
  steps.forEach((s) => s.sort((a, b) => (key(a) < key(b) ? -1 : 1)));
  const TOP = 48;
  const GAP_STEP = 55;
  const at = new Map<number, { x: number; y: number }>();
  const first = Math.min(steps[1]?.length ?? 1, 23);
  steps.forEach((files, s) => files.forEach((f, row) => at.set(f, { x: s * (PILL.w + GAP_STEP), y: TOP + (s ? row : (first - 1) / 2) * PILL.row })));
  const rows = Math.max(first, ...steps.map((s) => s.length));
  return { steps, at, width: steps.length * (PILL.w + GAP_STEP) - GAP_STEP, height: TOP + rows * PILL.row };
}

// ---- symbols
/** In how many files each exported name is taken by name, and how many take all of the file, where it is not known. */
export function symbolUse(scope: Scope, file: number, name: string, isDefault = false) {
  let named = 0;
  let whole = 0;
  for (const e of scope.usedBy.get(file) ?? []) {
    if (e.names.includes(name) || (isDefault && e.names.includes("default"))) named++;
    else if (e.names.includes("*")) whole++;
  }
  return { named, whole };
}

/** The calls between a file and the others. */
export const callsOf = (index: Index, file: number) => ({
  by: index.calls.filter((c) => c.to === file && c.from !== file),
  to: index.calls.filter((c) => c.from === file && c.to !== file),
});
/** In how many places each symbol is called, by `symbolKey`. */
export const symbolKey = (file: number, name: string) => `${file}:${name}`;
export function callCounts(index: Index) {
  const counts = new Map<string, number>();
  for (const c of index.calls) counts.set(symbolKey(c.to, c.name), (counts.get(symbolKey(c.to, c.name)) ?? 0) + 1);
  return counts;
}

// ---- the tree of files
export interface Branch {
  name: string;
  path: string;
  branches: Branch[];
  files: number[];
  count: number;
}
export function treeOf(index: Index, files: number[], whole = false): Branch {
  const root: Branch = { name: "", path: "", branches: [], files: [], count: files.length };
  for (const i of files) {
    let at = root;
    for (const name of folderOf(whole ? index.files[i]!.path : inPackage(index.files[i]!)).split("/").filter(Boolean)) {
      let next = at.branches.find((b) => b.name === name);
      if (!next) at.branches.push((next = { name, path: at.path ? `${at.path}/${name}` : name, branches: [], files: [], count: 0 }));
      next.count++;
      at = next;
    }
    at.files.push(i);
  }
  return root;
}
