/**
 * phx's own copy of each conversation, what was said on both sides, so listing, reopening and searching
 * do not depend on the files of Claude Code or Grok, which they delete or change as they like. Only what
 * was said in phx is here. Next to the notes of lib/memory.ts, and masked like them.
 */
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, unlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { memoryRoot, projectMemory } from "./memory.js";
import { redact } from "./redact.js";

export interface Said {
  role: "user" | "assistant";
  text: string;
  uuid?: string;
}

export interface Conversation {
  id: string;
  cwd: string;
  /** The model of the last answer. */
  model: string;
  messages: Said[];
}

export interface Stored extends Conversation {
  file: string;
  mtime: number;
}

const fileName = (id: string) => `${id.replace(/[^a-zA-Z0-9-]/g, "-")}.jsonl`;
export const conversationFile = (cwd: string, id: string) => join(projectMemory(cwd), "conversas", fileName(id));

const cache = new Map<string, { mtime: number; stored: Stored | undefined }>();

function load(file: string): Stored | undefined {
  try {
    const mtime = statSync(file).mtimeMs;
    const hit = cache.get(file);
    if (hit?.mtime === mtime) return hit.stored;
    const [head, ...lines] = readFileSync(file, "utf8").split("\n").filter(Boolean);
    const meta = JSON.parse(head!) as { id: string; cwd: string; model: string };
    const messages = lines.flatMap((l) => {
      try {
        return [JSON.parse(l) as Said];
      } catch {
        return [];
      }
    });
    const stored = { ...meta, messages, file, mtime };
    cache.set(file, { mtime, stored });
    return stored;
  } catch {
    return undefined;
  }
}

export const loadConversation = (cwd: string, id: string): Stored | undefined => load(conversationFile(cwd, id));

const same = (a: Said[], b: Said[]) => a.length <= b.length && a.every((m, i) => m.role === b[i]!.role && m.text === b[i]!.text);

/** Writes the whole conversation. Unchanged ones are left alone, so they keep their place in the list. */
export function saveConversation({ id, cwd, model, messages }: Conversation): void {
  const masked = messages.map((m) => ({ ...m, text: redact(m.text, cwd, true).text }));
  const old = loadConversation(cwd, id);
  if (old && old.messages.length === masked.length && same(old.messages, masked)) return;
  const file = conversationFile(cwd, id);
  mkdirSync(join(projectMemory(cwd), "conversas"), { recursive: true });
  writeFileSync(file, `${[{ id, cwd, model }, ...masked].map((x) => JSON.stringify(x)).join("\n")}\n`);
  cache.delete(file);
}

/** Drops `id` when `next` holds all of it: the same conversation, carried on under a new session id. */
export function supersede(cwd: string, id: string, next: string): void {
  const before = loadConversation(cwd, id);
  const after = loadConversation(cwd, next);
  if (before && after && same(before.messages, after.messages)) unlinkSync(before.file);
}

const list = (dir: string) => {
  try {
    return readdirSync(dir);
  } catch {
    return [];
  }
};

const inFolder = (dir: string) => list(dir).filter((f) => f.endsWith(".jsonl")).flatMap((f) => load(join(dir, f)) ?? []);

/** The conversations of one folder, or of every one; newest first. */
export function storedConversations(cwd?: string): Stored[] {
  const folders = cwd ? [projectMemory(cwd)] : list(memoryRoot()).map((p) => join(memoryRoot(), p));
  return folders.flatMap((f) => inFolder(join(f, "conversas"))).filter((c) => existsSync(c.file)).sort((a, b) => b.mtime - a.mtime);
}

/** The end of a conversation, for a model that has no session of its own to resume. */
export function carriedOver({ messages }: Conversation, limit = 40_000): string {
  const text = messages.map((m) => `${m.role === "user" ? "User" : "Assistant"}: ${m.text}`).join("\n\n");
  return [
    "This conversation started earlier and its session is gone. phx kept it: go on from here, as the same conversation.",
    `<conversation>\n${text.length > limit ? `…${text.slice(-limit)}` : text}\n</conversation>`,
  ].join("\n\n");
}
