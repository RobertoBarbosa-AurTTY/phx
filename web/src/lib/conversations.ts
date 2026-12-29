import "server-only";
import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, readFile, rename, stat, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import { promisify } from "node:util";
import { engine, fromEngine } from "./engine-client";

export interface Conversation {
  id: string;
  agent: "claude" | "deepseek" | "grok";
  title: string;
  ago: string;
  archived: boolean;
  /** Set when it is of another folder than the tab's: that folder's name. */
  folder?: string;
  /** In a search: the text around what was found. */
  snippet?: string;
}

interface Saved {
  id: string;
  agent: "claude" | "deepseek" | "grok";
  title: string;
  mtime: number;
  cwd: string;
  paths: string[];
  file: string;
  snippet?: string;
}

/** The saved conversations of every folder (all, or those `query` finds), and the one open in the tab in use. */
const read = (query?: string) => fromEngine<{ cwd: string; open?: string; list: Saved[] }>("conversations", query);
/** Claude Code has no "archived", so the ids are kept here: { "<session id>": "<when>" }. */
const ARCHIVE = join(homedir(), ".local", "state", "phoenix-a", "archived.json");

/** Same as phx's sidebar (ui/sidebarRows.ts). */
function ago(ms: number): string {
  const m = Math.floor((Date.now() - ms) / 60_000);
  if (m < 1) return "now";
  if (m < 60) return `${m}m`;
  if (m < 60 * 24) return `${Math.floor(m / 60)}h`;
  if (m < 60 * 24 * 7) return `${Math.floor(m / 1440)}d`;
  return `${Math.floor(m / 10080)}w`;
}

async function readArchive(): Promise<Record<string, string>> {
  if (!existsSync(ARCHIVE)) return {};
  return JSON.parse(await readFile(ARCHIVE, "utf8"));
}

export async function listConversations(query?: string): Promise<Conversation[]> {
  const [{ cwd, list }, archive] = await Promise.all([read(query), readArchive()]);
  return list.map((c) => ({
    id: c.id,
    agent: c.agent ?? "claude", // an engine started before this field existed does not send it
    title: c.title,
    ago: ago(c.mtime),
    archived: c.id in archive,
    folder: c.cwd === cwd ? undefined : c.cwd === homedir() ? "~" : basename(c.cwd),
    snippet: c.snippet,
  }));
}

export async function setArchived(id: string, archived: boolean): Promise<void> {
  const archive = await readArchive();
  if (archived) archive[id] = new Date().toISOString();
  else delete archive[id];
  await mkdir(dirname(ARCHIVE), { recursive: true });
  const draft = `${ARCHIVE}.${process.pid}.tmp`;
  await writeFile(draft, JSON.stringify(archive, null, 2));
  await rename(draft, ARCHIVE); // never leaves a half-written file
}

/** To the system trash, never a real delete: the same as the trash icon in phx. Returns what went wrong. */
export async function trashConversation(id: string): Promise<string | undefined> {
  const { open, list } = await read();
  const found = list.find((c) => c.id === id);
  if (!found || !existsSync(found.file)) return "This conversation is no longer there.";
  if (Date.now() - (await stat(found.file)).mtimeMs < 30_000) return "This conversation is being written right now. Try again when the answer ends.";
  await promisify(execFile)("gio", ["trash", ...found.paths.filter((p) => existsSync(/* turbopackIgnore: true */ p))]);
  await setArchived(id, false);
  // It was on the screen: phx goes on in a new one.
  if (open === id) (await engine("/ask", { method: "POST", body: JSON.stringify({ do: "action", id: "conv:0" }) })).resume();
}
