import { existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { storedConversations } from "../lib/conversations.js";
import { grokSessionDir, readGrokMessages } from "../providers/grokHistory";

/** Claude Code keeps one JSONL file per session under this folder. */
export function projectDir(cwd: string): string {
  return join(homedir(), ".claude", "projects", cwd.replace(/[^a-zA-Z0-9]/g, "-"));
}

export interface TranscriptMessage {
  role: "user" | "assistant";
  text: string;
  /** Claude Code's id of a user message: where an edit goes back to. */
  uuid?: string;
}

type Part = { type?: string; text?: string };

/** Plain text of a message content: the string itself, or its text parts (tool calls, results and thinking are left out). */
function contentText(content: unknown): string {
  if (typeof content === "string") return content;
  if (!Array.isArray(content)) return "";
  return (content as Part[]).filter((p) => p.type === "text" && p.text).map((p) => p.text).join("\n");
}

/** Text that Claude Code adds to the user's turn (slash commands, reminders, interruptions), not typed by the user. */
const injected = (text: string) => /^\s*<(command-|local-command|system-reminder|bash-|task-notification)/.test(text) || text.startsWith("[Request interrupted");

/**
 * The messages of a saved session, oldest first: what the user typed and the text of each answer.
 * Consecutive assistant lines (one per content block) are joined. [] when the file is gone.
 */
export function readTranscript(cwd: string, sessionId: string, dir = projectDir(cwd)): TranscriptMessage[] {
  if (sessionId.startsWith("grok:")) {
    const grok = grokSessionDir(sessionId.slice("grok:".length));
    return grok ? readGrokMessages(join(grok, "chat_history.jsonl")) : [];
  }
  const file = join(dir, `${sessionId}.jsonl`);
  if (!existsSync(file)) return [];
  const out: TranscriptMessage[] = [];
  for (const line of readFileSync(file, "utf8").split("\n")) {
    let entry: { type?: string; uuid?: string; isMeta?: boolean; isSidechain?: boolean; message?: { content?: unknown } };
    try {
      entry = JSON.parse(line);
    } catch {
      continue;
    }
    if ((entry.type !== "user" && entry.type !== "assistant") || entry.isMeta || entry.isSidechain) continue;
    const text = contentText(entry.message?.content).trim();
    if (!text || (entry.type === "user" && injected(text))) continue;
    const last = out[out.length - 1];
    if (entry.type === "assistant" && last?.role === "assistant") last.text += `\n\n${text}`;
    else out.push({ role: entry.type, text, ...(entry.type === "user" && entry.uuid ? { uuid: entry.uuid } : {}) });
  }
  return out;
}

/**
 * Where to resume to send the message `uuid` again: the last answer before it. null: it opened the
 * conversation, so a new one does the same. undefined: it cannot be told (not saved, or compacted away).
 */
export function rewindPoint(cwd: string, sessionId: string, uuid: string, dir = projectDir(cwd)): string | null | undefined {
  const file = join(dir, `${sessionId}.jsonl`);
  if (!existsSync(file)) return undefined;
  type Entry = { type?: string; uuid?: string; parentUuid?: string | null; isSidechain?: boolean };
  const byId = new Map<string, Entry>();
  let answered = false;
  let asked: Entry | undefined;
  for (const line of readFileSync(file, "utf8").split("\n")) {
    let entry: Entry;
    try {
      entry = JSON.parse(line);
    } catch {
      continue;
    }
    if (!entry.uuid || entry.isSidechain) continue;
    if (entry.uuid === uuid) {
      asked = entry;
      break;
    }
    byId.set(entry.uuid, entry);
    answered ||= entry.type === "assistant";
  }
  if (asked?.type !== "user") return undefined;
  let parent = asked.parentUuid;
  while (parent) {
    const entry = byId.get(parent);
    if (entry?.type === "assistant") return parent;
    parent = entry?.parentUuid;
  }
  return answered ? undefined : null;
}

/** What a saved session had used, for the status bar of a reopened tab. */
export interface TranscriptUsage {
  /** Prompt size of the last answer: what the next message starts from. */
  contextUsed: number;
  tokensIn: number;
  tokensOut: number;
  cacheRead: number;
}

/**
 * Token use of a saved session, from the `usage` of each answer. One answer is written as one
 * line per content block with the same usage, so each message id counts once. Subagents are left out.
 */
export function transcriptUsage(cwd: string, sessionId: string, dir = projectDir(cwd)): TranscriptUsage {
  const total: TranscriptUsage = { contextUsed: 0, tokensIn: 0, tokensOut: 0, cacheRead: 0 };
  const file = join(dir, `${sessionId}.jsonl`);
  if (!existsSync(file)) return total;
  const seen = new Set<string>();
  for (const line of readFileSync(file, "utf8").split("\n")) {
    let entry: { type?: string; isSidechain?: boolean; message?: { id?: string; usage?: Record<string, number> } };
    try {
      entry = JSON.parse(line);
    } catch {
      continue;
    }
    const u = entry.message?.usage;
    if (entry.type !== "assistant" || entry.isSidechain || !u) continue;
    const id = entry.message?.id;
    if (id && seen.has(id)) continue;
    if (id) seen.add(id);
    const prompt = (u.input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0);
    total.contextUsed = prompt;
    total.tokensIn += prompt;
    total.tokensOut += u.output_tokens ?? 0;
    total.cacheRead += u.cache_read_input_tokens ?? 0;
  }
  return total;
}

/** A saved session of this folder, for the sidebar history. */
export interface ConversationInfo {
  id: string;
  title: string;
  /** Last change, ms since the epoch. */
  mtime: number;
  /** Messages the user typed. */
  turns: number;
}

/** The first line of what the user asked, without the notes Phoenix A puts in front ("[The user …]"). */
export function promptTitle(text: string): string {
  // A session continued after a roll opens with a summary; its goal line is the real subject.
  const goal = text.startsWith("[") ? text.match(/^(?:Goal|Objetivo): (.+)$/m)?.[1] : undefined;
  if (goal) return goal.trim();
  const asked = text.startsWith("[") && text.includes("]\n\n") ? text.slice(text.lastIndexOf("]\n\n") + 3) : text;
  return asked.trim().split("\n")[0]!.trim();
}

/** The conversations of `cwd` that phx kept, newest first, at most `limit`. */
export function listConversations(cwd: string, limit = 30): ConversationInfo[] {
  return storedConversations(cwd)
    .slice(0, limit)
    .map((c) => {
      const asked = c.messages.filter((m) => m.role === "user");
      return { id: c.id, title: (asked[0] && promptTitle(asked[0].text)) || "(untitled)", mtime: c.mtime, turns: asked.length };
    });
}
