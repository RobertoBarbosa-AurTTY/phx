/**
 * What the engine (engine/server.ts) sends to the page, and what the page may ask of it.
 * The shapes are those of crates/engine/src/wire.rs.
 */
export interface Diff {
  file: string;
  startLine: number;
  before?: string;
  removed: string[];
  added: string[];
  after?: string;
  hidden: number;
}
export interface Quote {
  blockId: string;
  author: string;
  excerpt: string;
}
export interface FlowStep {
  text: string;
  shell: boolean;
  status: "pending" | "running" | "ok" | "fail" | "skipped";
  output?: string;
}
export type Block =
  | { kind: "user"; id: string; text: string; at?: number; images?: string[]; reply?: Quote; aside?: boolean; /** Present when the prompt can be edited and sent again. */ uuid?: string }
  | { kind: "text"; id: string; text: string; at?: number; agent?: string; model?: string }
  | ToolBlock
  | { kind: "shell"; id: string; command: string; output: string; exitCode: number }
  | { kind: "notice"; id: string; text: string; tone: "info" | "error" }
  | { kind: "flow"; id: string; name: string; reason: string; state: "ask" | "running" | "done" | "failed" | "skipped"; steps: FlowStep[] }
  | TeamBlock
  | DeliveryBlock;
/** The check of a piece of work the model says it finished. */
export interface DeliveryBlock {
  kind: "delivery";
  id: string;
  /** From 1. */
  round: number;
  state: "checking" | "ask" | "back" | "done" | "failed" | "waiting" | "stopped";
  title: string;
  /** It ended, and not everything could be verified. */
  unsure: boolean;
  /** The commands it asks leave for. */
  commands: string[];
  lines: { mark: "ok" | "warn" | "fail" | "unknown" | "note"; text: string; detail?: string }[];
  /** Its id in CodeTrust. */
  check?: string;
}
/** An agent that Claude started. Times in epoch milliseconds. */
export interface AgentRun {
  id: string;
  name: string;
  task: string;
  status: "running" | "ok" | "error" | "stopped";
  startedAt: number;
  lastAt: number;
  endedAt?: number;
  actions: number;
  log: { at: number; text: string }[];
  report?: string;
}
export interface TeamBlock {
  kind: "team";
  id: string;
  agents: AgentRun[];
}
export interface ToolBlock {
  kind: "tool";
  id: string;
  name: string;
  input: Record<string, unknown>;
  status: "running" | "ok" | "error" | "denied";
  result?: string;
  durationMs?: number;
  diff?: Diff;
  undone?: boolean;
  /** What the reviewer answered, in your place. */
  judged?: { by: string; allowed: boolean; why: string };
  /** The file can still be put back as it was before this edit. */
  undoable?: boolean;
}

export interface Limits {
  session?: number;
  week?: number;
  /** Epoch seconds. */
  sessionResets?: number;
  weekResets?: number;
}
export interface AppInfo {
  /** The site's build: when it changes, the page reloads. */
  version: string;
  tabs: { id: string; name: string; cwd: string; busy: boolean; unread: boolean; asking: boolean }[];
  active: number;
  effort: string;
  agent: { id: string; name: string };
  details: boolean;
  redact: boolean;
  /** The plan of the model in use; none for DeepSeek and the free model. */
  limits?: Limits;
  /** DeepSeek is paid per use. `until`: when peak (or off-peak) ends. */
  deepseek?: { balance?: number; peak: boolean; until: string };
  free?: { used: number; limit: number; warnAt: number };
  /** DeepClaude is sending work to DeepSeek now. */
  economy: boolean;
  models: { id: string; label: string; group: string; detail: string; unavailable?: string }[];
  /** Grows at each thing an agent does. */
  agentEvents: number;
  /** A newer version is out: the bar offers it. */
  update?: string;
}
export interface TabInfo {
  id: string;
  cwd: string;
  name: string;
  branch?: string;
  sessionId?: string;
  busy: boolean;
  thinking: boolean;
  mode: "agent" | "chat";
  model: string;
  modelLabel: string;
  permission?: { requestId: string; toolName: string; input: Record<string, unknown>; description?: string; editable: string; diff?: Diff; /** Why "always allow" does not cover it. */ danger?: string; /** The reviewer is about to answer it. */ judging: boolean };
  /** `editable`: it can go back to the box without losing a picture or a quote. */
  queue: { text: string; aside: boolean; editable: boolean }[];
  /** You stopped the turn: the queue waits for you. */
  held: boolean;
  tasks: { content: string; status: "pending" | "in_progress" | "completed" }[];
  contextUsed: number;
  contextWindow: number;
  tokensIn: number;
  tokensOut: number;
  cacheRead: number;
  /** When the answer being written was asked for. */
  since?: number;
  files: string[];
  mcp: { name: string; status: string }[];
  costUsd?: number;
}
export interface TicketRow {
  id: number;
  title: string;
  status: "open" | "done" | "cancelled";
  scope: string;
  result: string;
  opened: string;
  closed?: string;
  duration?: string;
}
export type Overlay =
  | { kind: "prompt"; title: string; secret: boolean; value: string; error?: string }
  | { kind: "file"; label: string; text: string; error?: string; note: boolean; busy?: boolean; canRestore?: boolean; /** An agent: its name, description and effort get fields. */ agent?: boolean }
  | { kind: "models" }
  | { kind: "agents" }
  | { kind: "tickets"; all: boolean }
  | { kind: "flows"; list: { name: string; description: string; trigger: string; steps: { text: string; shell: boolean }[]; body: string; path: string; runs: boolean }[] }
  | { kind: "notes"; list: { title: string }[] }
  | { kind: "usage"; text?: string; error?: string }
  /** /trace and /spending, in Markdown; without text, still being read. */
  | { kind: "report"; title: string; text?: string };
export interface LogLine {
  id: number;
  text: string;
  level: "error" | "warn" | "info" | "stack";
}
export interface LogsInfo {
  spec: string;
  live: boolean;
  tests: boolean;
  score?: { pass: number; fail: number };
  /** Lines before this one are gone. */
  first: number;
}
export interface Command {
  name: string;
  description: string;
}

/** Each part comes only when it changed; null = it is gone. */
export interface Patch {
  app?: AppInfo;
  tab?: TabInfo;
  tickets?: TicketRow[];
  overlay?: Overlay | null;
  commands?: Command[];
  logs?: LogsInfo | null;
  logLines?: LogLine[];
  /** `set` replaces or adds by position, `add` appends to the text already there, `length` cuts the rest. */
  blocks?: { tab: string; length: number; set: [number, Block][]; add: [number, string][] };
}

/** Everything the page shows, put together from the patches. */
export interface EngineState {
  app: AppInfo;
  tab: TabInfo;
  tickets: TicketRow[];
  overlay: Overlay | null;
  commands: Command[];
  logs: LogsInfo | null;
  logLines: LogLine[];
  blocks: Block[];
  blocksOf: string;
}

/** Pure: the state after a patch. The first patch of a connection has every part. */
export function applyPatch(old: EngineState | undefined, p: Patch): EngineState {
  const next = { ...old, ...p, blocks: old?.blocks ?? [] } as EngineState;
  const logs = p.logs !== undefined ? p.logs : (old?.logs ?? null);
  next.logs = logs;
  next.logLines = logs ? [...(old?.logLines ?? []).filter((l) => l.id >= logs.first && l.id < (p.logLines?.[0]?.id ?? Infinity)), ...(p.logLines ?? [])] : [];
  if (p.blocks) {
    const list = p.blocks.tab === old?.blocksOf ? old.blocks.slice(0, p.blocks.length) : [];
    for (const [i, b] of p.blocks.set) list[i] = b;
    for (const [i, more] of p.blocks.add) {
      const b = list[i];
      if (b?.kind === "text") list[i] = { ...b, text: b.text + more };
    }
    next.blocks = list;
    next.blocksOf = p.blocks.tab;
  }
  return next;
}

export interface Picture {
  mime: string;
  /** base64 */
  data: string;
  width: number;
  height: number;
}
/** What the page may ask. `tab` guards against acting on a tab that is no longer the active one. */
export type Ask =
  | { do: "submit"; tab: string; text: string; images?: Picture[]; replyTo?: string; aside?: boolean; /** The sent prompt this one takes the place of. */ editOf?: string }
  /** Lets a stopped queue go out. */
  | { do: "resume"; tab: string }
  | { do: "interrupt"; tab: string }
  /** One agent, of any tab; the conversation goes on. */
  | { do: "stopagent"; id: string }
  /** Agents that were cut short, of one conversation. */
  | { do: "resumeagents" | "dropagents"; ids: string[] }
  | { do: "permit"; tab: string; requestId: string; choice: "allow" | "always" | "deny"; edited?: string; answers?: Record<string, string> }
  | { do: "unqueue"; tab: string; index: number }
  /** One of phx's own click actions (ui/input/actions.ts); the engine lists the ones it takes. */
  | { do: "action"; id: string }
  /** A saved conversation of Claude or Grok, of any folder. */
  | { do: "open"; id: string }
  | { do: "agent"; id: string }
  | { do: "model"; index: number }
  | { do: "effort"; level: string }
  | { do: "ticket"; id: number; to: "done" | "cancelled" | "open" | "edit" | "new" }
  | { do: "answer"; text: string }
  | { do: "file"; what: "save" | "close" | "fix" | "restore"; text: string }
  | { do: "note"; index: number }
  | { do: "close" }
  | { do: "investigate"; line: number }
  | { do: "focus"; client: string; on: boolean };
