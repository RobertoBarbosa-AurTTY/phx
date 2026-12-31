/** What the drawing (components/learning/graph-view.ts) needs from any map. */
export interface MapNode {
  title: string;
  /** Index of the root node of its group: a book, a project, a kind of content. */
  book: number;
  /** 0 = the root of a group, 1+ = inside it. */
  depth: number;
  /** How big it is among the others, 0 to 1. Without it, the size comes from the number of links. */
  size?: number;
}
export interface MapData<N extends MapNode = MapNode> {
  nodes: N[];
  /** What is inside what: [parent, child]. */
  tree: [number, number][];
  /** What is related: [a, b, strength 0 to 1, why]. */
  same: [number, number, number, string[]][];
}

/** The knowledge graph (scripts/knowledge_graph.py): the subjects of the books and what joins them. */
/** `depth`: 0 = the book, 1 = chapter, 2+ = sections. */
export interface Subject extends MapNode {
  from: number;
  to: number;
  /** How its text starts. */
  text: string;
  /** Test questions about these pages, and how many the search got right. */
  tested: number;
  right: number;
  /** Only on the user's rules, which are in the same map: where it holds, and its file. */
  scope?: string;
  path?: string;
}
/** `tree` is the table of contents; `same` joins texts with the same meaning, with the words both share. */
export type Graph = MapData<Subject>;

/** What Claude Code and phx remember (read-memory.ts): project > memory > its paragraphs or sections. */
export interface MemoryNode extends MapNode {
  /** user, feedback, project or reference (Claude), estado or conversa (phx); undefined on a project. */
  type?: string;
  text: string;
  /** The project's folder or the memory's file. */
  path: string;
  /** Last change, ms since the epoch. */
  changed?: number;
  /** Whether MEMORY.md lists it: only the list is loaded in every conversation. Undefined on phx's memory. */
  listed?: boolean;
}
export type MemoryMapData = MapData<MemoryNode>;

/** What fills the context of the latest conversation (read-context.ts): kind > item. */
export interface ContextNode extends MapNode {
  /** Estimated; together they add up to the real total. */
  tokens: number;
  text: string;
  /** How many times it came in (a file read twice). */
  times: number;
}
export interface ContextMapData extends MapData<ContextNode> {
  conversation?: { title: string; folder: string; changed: number; tokens: number; model: string };
}

/** The similarity discounts each book's own voice, so the numbers are low: 0.3 is already a real link. */
export const strength = (similarity: number) => (similarity >= 0.45 ? "forte" : similarity >= 0.36 ? "média" : "leve");
