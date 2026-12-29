import { existsSync, readFileSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import type { TranscriptMessage } from "../claude/history";

/** Grok Build keeps one folder per session: ~/.grok/sessions/<url-encoded cwd>/<id>/. */
export const grokSessionsRoot = (home = homedir()): string => join(home, ".grok", "sessions");

/** What the user typed: without the wrapper and the instructions phx sends with the first message. "" for Grok's own notes. */
function typed(text: string): string {
  const query = text.match(/<user_query>\n?([\s\S]*?)\n?<\/user_query>/)?.[1];
  return (query ?? "").replace(/<agent_instructions>[\s\S]*?<\/agent_instructions>/g, "").trim();
}

/** The messages in a session's chat_history.jsonl, oldest first. [] when the file is gone. */
export function readGrokMessages(file: string): TranscriptMessage[] {
  if (!existsSync(file)) return [];
  const out: TranscriptMessage[] = [];
  for (const line of readFileSync(file, "utf8").split("\n")) {
    let e: { type?: string; synthetic_reason?: string; content?: unknown };
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    if ((e.type !== "user" && e.type !== "assistant") || e.synthetic_reason) continue;
    const raw = typeof e.content === "string" ? e.content : Array.isArray(e.content) ? e.content.map((p) => (p?.type === "text" ? p.text : "")).join("\n") : "";
    const text = e.type === "user" ? typed(raw) : raw.trim();
    if (!text) continue;
    const last = out[out.length - 1];
    if (e.type === "assistant" && last?.role === "assistant") last.text += `\n\n${text}`;
    else out.push({ role: e.type, text });
  }
  return out;
}

/** The folder of a session, whichever directory it was started in. */
export function grokSessionDir(id: string, root = grokSessionsRoot()): string | undefined {
  if (!/^[\w-]+$/.test(id) || !existsSync(root)) return undefined;
  return readdirSync(root).map((cwd) => join(root, cwd, id)).find((dir) => existsSync(join(dir, "chat_history.jsonl")));
}
