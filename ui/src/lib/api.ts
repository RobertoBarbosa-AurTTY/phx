/** The way to the Rust side: commands, live patches and pictures. Nothing here speaks HTTP. */
import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { Agent } from "./agents";
import type { FileName, Files } from "./architecture";
import type { Job, Staged } from "./books";
import type { Conversation } from "./conversations";
import type { AttackEvent } from "./attack";
import type { AuditEvent } from "./audit";
import type { Ask, Patch } from "./engine";
import type { ContextMapData, Graph, MemoryMapData } from "./graph";
import type { DayHistory } from "./history";
import type { Book, Heading, Passage, SearchMode } from "./library";
import type { Usage } from "./usage";

/** What went wrong, as the page shows it. Commands fail with the sentence itself. */
export const messageOf = (error: unknown) => (typeof error === "string" ? error : error instanceof Error ? error.message : "phx did not answer.");

/** A picture of the engine or of the disk, for an <img>. */
const picture = (kind: "image" | "page" | "icon", query: Record<string, string | number>) =>
  `${convertFileSrc("", "phx")}${kind}?${new URLSearchParams(Object.entries(query).map(([k, v]) => [k, String(v)]))}`;

export const imageById = (id: string) => picture("image", { id });
export const imageByPath = (src: string) => picture("image", { src });
export const pageImage = (slug: string, page: number, width: number, version: string) => picture("page", { slug, page, width, version });
export const iconImage = (name: string) => picture("icon", { name, dark: 1 });

// ---- the engine
export const ask = (what: Ask) => invoke<void>("ask", { ask: what });
export function connect(client: string, onPatch: (patch: Patch) => void) {
  const patches = new Channel<Patch>();
  patches.onmessage = onPatch;
  return invoke<void>("connect", { client, patches });
}
export const update = () => invoke<string>("update");
export const leave = (client: string) => invoke<void>("leave", { client });
export const files = (query: string) => invoke<string[]>("files", { query });
export const agents = () => invoke<Agent[]>("agents");
export const conversations = (query = "") => invoke<Conversation[]>("conversations", { query });
export const changeConversation = (id: string, change: "archive" | "unarchive" | "delete") => invoke<void>("change_conversation", { id, change });
export const usage = () => invoke<Usage>("usage");
export const today = () => invoke<DayHistory>("today");

// ---- memory
export interface Maps {
  knowledge: Graph;
  memory: MemoryMapData;
  context: ContextMapData;
}
export const map = <M extends keyof Maps>(name: M) => invoke<Maps[M]>("map", { name });
export interface NoteFile {
  text: string;
  changed: number;
}
export const openMemory = (path: string) => invoke<NoteFile>("open_memory", { path });
export const saveMemory = (path: string, text: string, opened: number) => invoke<void>("save_memory", { path, text, opened });
export const deleteMemory = (path: string) => invoke<void>("delete_memory", { path });

// ---- the library
export const books = () => invoke<Book[]>("books");
export const toc = (slug: string) => invoke<Heading[]>("book_toc", { slug });
export const pageText = (slug: string, page: number) => invoke<string>("book_text", { slug, page });
export const search = (query: string, mode: SearchMode, book?: string) => invoke<Passage[]>("search_books", { query, mode, book });
export type BookAsk = { do: "add"; id: string; file: string; title: string; author: string } | { do: "discard"; id: string } | { do: "index" } | { do: "dismiss"; file: string };
export const bookJobs = () => invoke<Job[]>("book_jobs");
export const askBooks = (what: BookAsk) => invoke<Job[]>("ask_books", { ask: what });
/** The bytes go as they are, not as JSON. */
export const stageBook = async (file: File) => invoke<Staged>("stage_book", new Uint8Array(await file.arrayBuffer()), { headers: { name: encodeURIComponent(file.name) } });

// ---- architecture
export interface Project {
  files: Files;
  dir: string;
  home: boolean;
  tools: string;
}
export const project = (cwd: string) => invoke<Project>("project", { cwd });
export const saveProject = (cwd: string, name: FileName, text: string, seen: number, generated?: string) => invoke<number>("save_project", { cwd, name, text, seen, generated });
export const newProject = (name: string) => invoke<string>("new_project", { name });

// ---- voice
type VoiceAsk = { op: "warm" } | { op: "stt"; audio: string } | { op: "tts"; text: string };
export const voice = <T>(what: VoiceAsk) => invoke<T>("voice", { ask: what });

// ---- security (layer 1 audit)
/** Streams the read-only audit of a folder, event by event, until it resolves. */
export function audit(folder: string, onEvent: (event: AuditEvent) => void) {
  const events = new Channel<AuditEvent>();
  events.onmessage = onEvent;
  return invoke<void>("audit", { folder, events });
}

export interface AttackArgs {
  url: string;
  authorized: boolean;
  destructive: boolean;
  identities: { name: string; header: string }[];
}
/** Streams the live attack of a running target, event by event, until it resolves. */
export function attack(args: AttackArgs, onEvent: (event: AttackEvent) => void) {
  const events = new Channel<AttackEvent>();
  events.onmessage = onEvent;
  return invoke<void>("attack", { ...args, events });
}
