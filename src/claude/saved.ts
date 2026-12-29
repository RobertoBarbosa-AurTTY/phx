/** A conversation as phx reopens it: its own copy first; Claude Code's or Grok's file only for a tab older than that copy. */
import { existsSync } from "node:fs";
import { join } from "node:path";
import { loadConversation } from "../lib/conversations.js";
import { grokSessionDir } from "../providers/grokHistory.js";
import { type TranscriptMessage, projectDir, readTranscript } from "./history.js";

export const savedMessages = (cwd: string, id: string): TranscriptMessage[] => loadConversation(cwd, id)?.messages ?? readTranscript(cwd, id);

/** The files Claude Code or Grok keep of a session, those that are still there. */
export function sessionFiles(cwd: string, id: string): string[] {
  if (id.startsWith("grok:")) {
    const dir = grokSessionDir(id.slice("grok:".length));
    return dir ? [dir] : [];
  }
  const base = join(projectDir(cwd), id);
  return [`${base}.jsonl`, base].filter((p) => existsSync(p));
}

/** Whether the model's own program can still resume the session. */
export const canResume = (cwd: string, id: string) => (id.startsWith("grok:") ? sessionFiles(cwd, id).length > 0 : existsSync(join(projectDir(cwd), `${id}.jsonl`)));
