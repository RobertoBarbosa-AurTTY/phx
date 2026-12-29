/** Every conversation of every folder, from phx's own copy (lib/conversations.ts). */
import { tmpdir } from "node:os";
import { type Stored, storedConversations } from "../lib/conversations.js";
import { projectMemory, sessionNames } from "../lib/memory.js";
import { join } from "node:path";
import { promptTitle } from "./history.js";
import { sessionFiles } from "./saved.js";

export interface AnyConversation {
  /** Grok ids carry "grok:", as the tab's session id does. */
  id: string;
  /** DeepSeek runs inside Claude Code, so its conversations are Claude files whose answers name a DeepSeek model. */
  agent: "claude" | "deepseek" | "grok";
  /** The model of the last answer, when the file says it (not in Grok's). */
  model?: string;
  title: string;
  mtime: number;
  cwd: string;
  /** What goes to the trash with it. */
  paths: string[];
  /** phx's copy, for a reference link. */
  file: string;
}

export interface Found extends AnyConversation {
  /** The text around the first match. */
  snippet: string;
}

interface Entry {
  info: AnyConversation;
  texts: string[];
  folded?: string[];
}

const cache = new WeakMap<Stored, Entry>();

/** Lower case without accents, one character for each one, so a position is the same in both. */
const fold = (s: string) => s.replace(/[\s\S]/g, (c) => c.normalize("NFD")[0]!.toLowerCase()[0]!);

/** Scratch folders: sessions of throwaway work, not conversations to come back to. */
const scratch = (cwd: string) => [tmpdir(), "/tmp"].some((t) => cwd === t || cwd.startsWith(`${t}/`));

function entry(c: Stored): Entry {
  const hit = cache.get(c);
  if (hit) return hit;
  const agent = c.id.startsWith("grok:") ? ("grok" as const) : c.model.startsWith("deepseek") ? ("deepseek" as const) : ("claude" as const);
  const first = c.messages.find((m) => m.role === "user");
  // The note of lib/memory.ts goes to the trash with the conversation, or a new one would still be told of it.
  const suffix = `_${c.id.replace(/[^a-zA-Z0-9-]/g, "-")}.md`;
  const notes = sessionNames(c.cwd).filter((n) => n.endsWith(suffix)).map((n) => join(projectMemory(c.cwd), "sessoes", n));
  const info = { id: c.id, agent, model: c.model, title: (first && promptTitle(first.text)) || "(untitled)", mtime: c.mtime, cwd: c.cwd, paths: [c.file, ...notes, ...sessionFiles(c.cwd, c.id)], file: c.file };
  const made = { info, texts: c.messages.map((m) => m.text) };
  cache.set(c, made);
  return made;
}

const entries = (keepScratch: boolean) => storedConversations().filter((c) => keepScratch || !scratch(c.cwd)).map(entry);

export function allConversations(keepScratch = false): AnyConversation[] {
  return entries(keepScratch).map((e) => e.info);
}

/** Those whose title or messages contain `query`, ignoring case and accents; newest first. */
export function searchConversations(query: string, keepScratch = false): Found[] {
  const wanted = fold(query.trim());
  if (!wanted) return [];
  const out: Found[] = [];
  for (const e of entries(keepScratch)) {
    e.folded ??= e.texts.map(fold);
    const i = e.folded.findIndex((t) => t.includes(wanted));
    if (i < 0) {
      if (fold(e.info.title).includes(wanted)) out.push({ ...e.info, snippet: "" });
      continue;
    }
    const at = e.folded[i]!.indexOf(wanted);
    const from = Math.max(0, at - 30);
    const snippet = e.texts[i]!.slice(from, at + wanted.length + 60).replace(/\s+/g, " ").trim();
    out.push({ ...e.info, snippet: `${from ? "…" : ""}${snippet}…` });
  }
  return out;
}
