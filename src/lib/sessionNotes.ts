/** The conversations in phx's memory (lib/memory.ts), as the history tab lists them. */
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { readFrontmatter } from "./frontmatter.js";
import { memoryRoot } from "./memory.js";

const list = (dir: string) => {
  try {
    return readdirSync(dir);
  } catch {
    return [];
  }
};

export interface SessionNote {
  id: string;
  title: string;
  /** Full path of the project the session belonged to. */
  project: string;
  /** Local date-time, YYYY-MM-DDTHH:MM. */
  started: string;
  turns: number;
  path: string;
}

export function parseSessionNote(text: string, path: string): SessionNote | undefined {
  const note = readFrontmatter(text);
  if (!note) return undefined;
  const { meta, body } = note;
  const id = meta.session_id;
  if (!id) return undefined;
  return {
    id,
    title: body.match(/^#\s+(.+)$/m)?.[1]?.trim() ?? "",
    project: meta.projeto ?? "",
    started: meta.inicio ?? "",
    turns: Number(meta.trocas) || 0,
    path,
  };
}

/** Every conversation phx recorded, of every project, newest first. */
export function listSessionNotes(): SessionNote[] {
  const root = memoryRoot();
  const out: SessionNote[] = [];
  for (const project of list(root)) {
    const dir = join(root, project, "sessoes");
    for (const f of list(dir).filter((f) => f.endsWith(".md"))) {
      try {
        const path = join(dir, f);
        const s = parseSessionNote(readFileSync(path, "utf8"), path);
        if (s) out.push(s);
      } catch {
        // An unreadable note is skipped, not fatal.
      }
    }
  }
  return out.sort((a, b) => b.started.localeCompare(a.started));
}
