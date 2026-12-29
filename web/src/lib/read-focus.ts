import "server-only";
import { readFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { type Focus, type Lesson, summarizeFocus } from "./focus";
import type { Studied } from "./schedule";

const LOG = join(process.env.MEMORIA_DIR ?? join(homedir(), "memoria"), "professor", "progresso.jsonl");

export async function readFocus(today: string, studied: Studied[]): Promise<Focus> {
  const text = await readFile(LOG, "utf8").catch(() => "");
  const lessons = text.split("\n").flatMap((line) => {
    try {
      return line.trim() ? [JSON.parse(line) as Lesson] : [];
    } catch {
      return []; // a line cut in half does not take the page down
    }
  });
  return summarizeFocus(lessons, today, studied);
}
