/** The way to the Rust side: commands, live patches and pictures. Nothing here speaks HTTP. */
import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { AgentEvents, RoleDraft } from "./agentops";
import type { Agent } from "./agents";
import type { FileName, Files } from "./architecture";
import type { Job, Staged } from "./books";
import type { Impact, Index } from "./codegraph";
import type { Check, Now, Stage } from "./codetrust";
import type { Conversation } from "./conversations";
import type { AttackEvent, Exchange } from "./attack";
import type { AuditEvent } from "./audit";
import type { Ask, Patch } from "./engine";
import type { ContextMapData, Graph, MemoryMapData } from "./graph";
import type { DayHistory } from "./history";
import type { Book, Heading, Passage, SearchMode } from "./library";
import type { Place } from "./security-map";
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
export const windowControl = (act: "drag" | "minimize" | "maximize" | "close") => invoke<void>("window_control", { act });
export const update = () => invoke<string>("update");
export const leave = (client: string) => invoke<void>("leave", { client });
export const files = (query: string) => invoke<string[]>("files", { query });
export const agents = () => invoke<Agent[]>("agents");
export const agentEvents = () => invoke<AgentEvents>("agent_events");
export const saveRole = (draft: RoleDraft) => invoke<void>("save_role", { draft });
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

// ---- the graph of the code
/** Reads again only what changed since the last time. */
export const codeGraph = (cwd: string) => invoke<Index>("code_graph", { cwd });
export const codeImpact = (cwd: string, file: string) => invoke<Impact>("code_impact", { cwd, file });
export const codeSource = (cwd: string, file: string) => invoke<string>("code_source", { cwd, file });

// ---- whether what changed is verified
/** What a check would run now. Nothing runs. */
export const trustNow = (cwd: string) => invoke<Now>("trust_now", { cwd });
export const trustHistory = () => invoke<Check[]>("trust_history");
/** Runs the types, the tests and the security tools, telling each stage as it ends. Resolves to the id of the check. */
export function trustCheck(cwd: string, request: string, said: string, onStage: (stage: Stage) => void) {
  const events = new Channel<Stage>();
  events.onmessage = onStage;
  return invoke<string>("trust_check", { cwd, request, said, events });
}
export const trustStop = () => invoke<void>("trust_stop");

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

/** Where the code declares each route that was attacked. A route that is not found is left out. */
export const locate = (folder: string, paths: string[]) => invoke<Place[]>("locate", { folder, paths });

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

export interface RepeatArgs {
  base: string;
  authorized: boolean;
  request: string;
  /** Index of the identity to send as, or null for nobody. */
  sendAs: number | null;
  identities: { name: string; header: string }[];
}
/** Sends ONE request from the workbench and returns its answer. Scope-locked; the account header is masked. */
export const repeat = (args: RepeatArgs) => invoke<Exchange>("repeat", { ...args } as Record<string, unknown>);
