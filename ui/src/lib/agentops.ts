/**
 * What the AgentOps tab shows, worked out of the events the engine wrote down (crates/domain/src/agentops.rs). Nothing is
 * filled in: what was not reported stays undefined.
 */
import { elapsed } from "./format";
import { QUIET_MS } from "./team";

type TaskStatus = "pending" | "in_progress" | "completed";
type What =
  | { kind: "registered" }
  | { kind: "run"; project: string; title: string; provider: string; model: string }
  | { kind: "task"; task: string; title: string; status: TaskStatus; needs: string[]; owner?: string }
  | { kind: "dropped"; task: string }
  | { kind: "held"; task: string; why: string }
  | { kind: "started"; task_number?: string; name: string; task: string; provider: string; model?: string }
  | { kind: "action"; doing: string; actions: number; tokens?: number }
  | { kind: "waiting"; why: string }
  | { kind: "resumed" }
  | { kind: "ended"; status: "ok" | "error" | "stopped"; /** phx stopped it after these minutes. */ limit?: number; report?: string }
  | { kind: "reported"; report: string; tokens?: number }
  | { kind: "used"; models: Use[] };
/** What an answer used of one model, its agents included. */
export interface Use {
  model: string;
  /** Not served by the cache. */
  input: number;
  output: number;
  cached: number;
  /** By the price list; none when it is not charged per use. */
  usd?: number;
}
export type AgentEvent = { at: number; run: string; /** None: the conversation, which coordinates. */ agent?: string } & What;
export interface Current {
  tab: string;
  run: string;
  live: string[];
}
/** An agent that was cut short and can go on (crates/domain/src/unfinished.rs). */
export interface Unfinished {
  id: string;
  run: string;
  /** Its conversation: agents go on together only in the same one. */
  session: string;
  worked_ms: number;
  minutes: number | null;
}
export interface AgentEvents {
  events: AgentEvent[];
  current: Current[];
  unfinished: Unfinished[];
  team: Role[];
}
/** A fixed agent: a file of the user (crates/domain/src/team.rs). */
export interface Role {
  id: string;
  name: string;
  description: string;
  model: string;
  can: string[];
  /** After these, at work, phx stops it. */
  minutes: number;
  standing: "ready" | "off" | "deepseek" | "unconnected";
  prompt: string;
  path: string;
}
/** What the form of an agent has. Without an id, a new one. */
export type RoleDraft = Pick<Role, "name" | "description" | "model" | "can" | "minutes" | "prompt"> & { id?: string; enabled: boolean };
export const draftOf = ({ id, name, description, model, can, minutes, prompt, standing }: Role): RoleDraft => ({ id, name, description, model, can, minutes, prompt, enabled: standing !== "off" });
export const NEW_ROLE: RoleDraft = { name: "", description: "", model: "haiku", can: ["read"], minutes: 30, prompt: "", enabled: true };

/** `lost`: it never said it ended, and this phx is not following it. `resumable`: it was cut short, and can go on. */
export type Status = "running" | "waiting" | "resumable" | "ok" | "error" | "stopped" | "timeout" | "lost";
export interface Execution {
  id: string;
  /** The number of its task. */
  on?: string;
  name: string;
  task: string;
  provider: string;
  model?: string;
  status: Status;
  /** What it waits for. */
  why?: string;
  startedAt: number;
  lastAt: number;
  endedAt?: number;
  attempts: number;
  actions: number;
  tokens?: number;
  log: { at: number; text: string }[];
  report?: string;
  /** What is kept of it, to go on. */
  cut?: Unfinished;
}
/** A task of the list the conversation keeps. */
export interface Task {
  number: string;
  title: string;
  status: TaskStatus;
  /** The numbers of those that come before it. */
  needs: string[];
  owner?: string;
  /** Why phx did not let an agent start on it, the last time. */
  held?: string;
}
export interface Run {
  id: string;
  project: string;
  title: string;
  startedAt: number;
  /** The tab it is the last run of. */
  tab?: string;
  /** The conversation: it coordinates. */
  lead: Execution;
  agents: Execution[];
  used: Use[];
  tasks: Task[];
}

/** The id of the conversation among the agents of a run. */
export const LEAD = "";
const begun = (who: Pick<Execution, "id" | "name" | "task" | "provider" | "model">, at: number): Execution => ({ ...who, status: "running", startedAt: at, lastAt: at, attempts: 1, actions: 0, log: [] });

/** The runs, the newest first. */
export function runsOf({ events, current, unfinished }: Pick<AgentEvents, "events" | "current" | "unfinished">): Run[] {
  const runs = new Map<string, Run>();
  const tabs = new Map(current.map((c) => [c.run, c.tab]));
  const live = new Set(current.flatMap((c) => c.live));
  const cut = new Map(unfinished.map((u) => [u.id, u]));
  for (const e of events) {
    if (e.kind === "run") {
      const lead = begun({ id: LEAD, name: "orchestrator", task: e.title, provider: e.provider, model: e.model }, e.at);
      runs.set(e.run, { id: e.run, project: e.project, title: e.title, startedAt: e.at, tab: tabs.get(e.run), lead, agents: [], used: [], tasks: [] });
      continue;
    }
    // Its beginning is older than what is read.
    const run = runs.get(e.run);
    if (!run) continue;
    if (e.kind === "used") {
      run.used.push(...e.models);
      continue;
    }
    if (e.kind === "task") {
      const { task: number, title, status, needs, owner } = e;
      const at = run.tasks.findIndex((t) => t.number === number);
      run.tasks.splice(at < 0 ? run.tasks.length : at, 1, { number, title, status, needs, owner, held: run.tasks[at]?.held });
      continue;
    }
    if (e.kind === "dropped") {
      run.tasks = run.tasks.filter((t) => t.number !== e.task);
      continue;
    }
    if (e.kind === "held") {
      const task = run.tasks.find((t) => t.number === e.task);
      if (task) task.held = e.why;
      continue;
    }
    const a = e.agent ? run.agents.find((x) => x.id === e.agent) : run.lead;
    if (e.kind === "started") {
      if (a) Object.assign(a, { status: "running", why: undefined, endedAt: undefined, report: undefined, startedAt: e.at, lastAt: e.at, attempts: a.attempts + 1 });
      else run.agents.push({ ...begun({ id: e.agent ?? "", name: e.name, task: e.task, provider: e.provider, model: e.model }, e.at), on: e.task_number });
      continue;
    }
    if (!a) continue;
    a.lastAt = e.at;
    // An agent that ended made it answer again.
    if (a === run.lead && e.kind === "action") Object.assign(a, { status: "running", endedAt: undefined });
    if (e.kind === "action") {
      // Agents tell their own count; of the conversation each action is an event.
      a.actions = a === run.lead ? a.actions + 1 : Math.max(a.actions, e.actions);
      a.tokens = e.tokens ?? a.tokens;
      a.log.push({ at: e.at, text: e.doing });
    } else if (e.kind === "waiting") [a.status, a.why] = ["waiting", e.why];
    else if (e.kind === "resumed") [a.status, a.why] = ["running", undefined];
    else if (e.kind === "ended") Object.assign(a, { status: e.limit ? "timeout" : e.status, why: undefined, endedAt: e.at, report: e.limit ? `phx stopped it: it worked for more than ${e.limit} min` : e.report });
    else if (e.kind === "reported") [a.report, a.tokens] = [a.status === "timeout" ? a.report : e.report, e.tokens ?? a.tokens];
  }
  for (const run of runs.values())
    for (const a of run.agents) {
      if (live.has(a.id)) continue;
      const u = cut.get(a.id);
      if (u?.run === run.id) Object.assign(a, { status: "resumable", cut: u });
      else if (!a.endedAt) a.status = "lost";
    }
  return [...runs.values()].reverse();
}

export type Look = Status | "pending" | "blocked" | "quiet" | "idle" | "off" | "deepseek" | "unconnected";
export const failed = (a: Execution) => a.status === "error" || a.status === "timeout";
export const isLive = (a: Execution) => a.status === "running" || a.status === "waiting";
export const lookOf = (a: Execution, now: number): Look => (a.status === "running" && now - a.lastAt >= QUIET_MS ? "quiet" : a.status);

type Tab = { id: string; busy: boolean; asking: boolean };
export interface Seen {
  look: Look;
  text?: string;
}
/** What the conversation is doing: its tab knows it, while there is one. */
export function coordinator(run: Run, tab: Omit<Tab, "id"> | undefined): Seen {
  const live = run.agents.filter(isLive).length;
  if (tab?.asking) return { look: "waiting", text: "waiting for you" };
  // At work through them: "waiting" is only for what waits for the user.
  if (live) return { look: "running", text: `waiting for ${live} agent${live === 1 ? "" : "s"}` };
  if (tab?.busy) return { look: "running" };
  return { look: run.lead.endedAt ? run.lead.status : "lost" };
}
export const isActive = (run: Run, tabs: Tab[]) => run.agents.some(isLive) || !!tabs.find((t) => t.id === run.tab)?.busy;

/** A part of a request: a task with the agents that worked on it, or an agent nobody made a task for. */
export interface Part {
  /** `#` and the number of the task, or the id of the agent. */
  id: string;
  number?: string;
  title: string;
  status?: TaskStatus;
  needs: string[];
  owner?: string;
  held?: string;
  agents: Execution[];
}
export function partsOf(run: Run): Part[] {
  const numbers = new Set(run.tasks.map((t) => t.number));
  const tasks = run.tasks.map((t) => ({ ...t, id: `#${t.number}`, agents: run.agents.filter((a) => a.on === t.number) }));
  const loose = run.agents.filter((a) => !a.on || !numbers.has(a.on)).map((a) => ({ id: a.id, title: a.task || a.name, needs: [], agents: [a] }));
  return [...tasks, ...loose];
}
const openNeeds = (part: Part, parts: Part[]) => parts.filter((p) => p.number && part.needs.includes(p.number) && p.status !== "completed");

/** How a part stands. `active`: its request is still being worked on. */
export function seenPart(part: Part, parts: Part[], active: boolean, now: number): Seen {
  const last = part.agents.at(-1);
  if (part.status === "completed") return { look: "ok" };
  if (last && (isLive(last) || last.status !== "ok" || !part.status)) return { look: lookOf(last, now), text: sayOf(last, now) };
  // The agent is done; the conversation did not say yet that the task is.
  if (last) return active ? { look: "running", text: "result being checked" } : { look: "ok", text: "ended, not confirmed" };
  if (openNeeds(part, parts).length) return { look: "blocked" };
  if (part.status === "in_progress") return active ? { look: "running", text: "by the orchestrator" } : { look: "stopped", text: "left unfinished" };
  return { look: "pending", text: active ? (part.owner ? "assigned" : undefined) : "never started" };
}
/** What a part waits for. */
export function reasonOf(part: Part, parts: Part[], active: boolean, now: number): string {
  const word: Partial<Record<Look, string>> = { pending: "not started", blocked: "waiting too", error: "failed", timeout: "out of time", stopped: "stopped", resumable: "cut short, can be resumed", lost: "not followed", ok: "not confirmed" };
  return `Needs ${openNeeds(part, parts).map((p) => `#${p.number} ${p.title}, ${word[seenPart(p, parts, active, now).look] ?? "still running"}`).join(" and ")}`;
}
/** More than the word of its state, when there is more to say. */
export function sayOf(a: Execution, now: number): string | undefined {
  const look = lookOf(a, now);
  if (look === "waiting") return `waiting for ${a.why}`;
  return look === "quiet" ? `quiet for ${elapsed(now - a.lastAt)}` : undefined;
}

/** An agent phx knows, at work or not. */
export interface Member {
  id: string;
  name: string;
  /** None: it is not a fixed one; Claude Code offers it, or it was seen working. */
  role?: Role;
  /** Its executions, the newest first. */
  past: Execution[];
}
/** The fixed ones first; any other registers itself, by being offered or by working. */
export function membersOf({ events, team }: Pick<AgentEvents, "events" | "team">, runs: Run[]): Member[] {
  const past = new Map<string, Execution[]>();
  for (const a of runs.flatMap((r) => r.agents)) past.set(a.name, [...(past.get(a.name) ?? []), a]);
  const others = new Set([...events.flatMap((e) => (e.kind === "registered" && e.agent ? e.agent : [])), ...past.keys()]);
  for (const r of team) others.delete(r.id);
  const of = (id: string) => (past.get(id) ?? []).toSorted((a, b) => b.startedAt - a.startedAt);
  return [...team.map((r) => ({ id: r.id, name: r.name, role: r, past: of(r.id) })), ...[...others].sort().map((id) => ({ id, name: id, past: of(id) }))];
}
/** Of one that is not working. */
export const standing = (m: Member): Look => (m.role && m.role.standing !== "ready" ? m.role.standing : "idle");

export interface Costs {
  /** Exact, as the program told it, agents included. */
  models: (Use & { provider: string; requests: number })[];
  /** By the price list, of what is charged per use; none when nothing is. */
  usd?: number;
  /** Requests that did not tell what they used. */
  untold: number;
  agents: { key: string; name: string; model?: string; provider: string; times: number; ms: number; failed: number; retries: number; tokens?: number }[];
  /** Work handed to another program, whose use is not in `models`. */
  handed: number;
}
/** What requests used, by model and by agent. */
export function costsOf(runs: Run[]): Costs {
  const models = new Map<string, Costs["models"][number]>();
  const agents = new Map<string, Costs["agents"][number]>();
  for (const run of runs) {
    const { provider } = run.lead;
    const seen = new Set<string>();
    for (const u of run.used) {
      const key = `${provider} ${u.model}`;
      const m = models.get(key) ?? { model: u.model, provider, requests: 0, input: 0, output: 0, cached: 0 };
      const usd = u.usd === undefined ? m.usd : (m.usd ?? 0) + u.usd;
      models.set(key, { ...m, usd, requests: m.requests + (seen.has(key) ? 0 : 1), input: m.input + u.input, output: m.output + u.output, cached: m.cached + u.cached });
      seen.add(key);
    }
    for (const a of [run.lead, ...run.agents]) {
      const key = `${a === run.lead} ${a.name} ${a.provider} ${a.model}`;
      const g = agents.get(key) ?? { key, name: a.name, model: a.model, provider: a.provider, times: 0, ms: 0, failed: 0, retries: 0 };
      agents.set(key, { ...g, times: g.times + 1, ms: g.ms + (a.endedAt ? a.endedAt - a.startedAt : 0), failed: g.failed + (failed(a) ? 1 : 0), retries: g.retries + a.attempts - 1, tokens: a.tokens === undefined ? g.tokens : (g.tokens ?? 0) + a.tokens });
    }
  }
  const paid = [...models.values()].flatMap((m) => m.usd ?? []);
  return {
    models: [...models.values()].sort((a, b) => b.input + b.output - a.input - a.output),
    usd: paid.length ? paid.reduce((a, b) => a + b, 0) : undefined,
    untold: runs.filter((r) => !r.used.length).length,
    agents: [...agents.values()].sort((a, b) => (b.tokens ?? -1) - (a.tokens ?? -1)),
    handed: runs.flatMap((r) => r.agents.filter((a) => a.provider !== r.lead.provider)).length,
  };
}

/** A request to see the team at work: up to three that only read, the cheap ones first. */
export function tryOut(team: Role[]): string | undefined {
  const cheap = (r: Role) => (r.model === "haiku" ? 0 : r.model === "sonnet" ? 1 : 2);
  const some = team.filter((r) => r.standing === "ready" && r.can.every((c) => c === "read")).sort((a, b) => cheap(a) - cheap(b)).slice(0, 3);
  if (!some.length) return;
  const names = some.map((r) => r.id);
  const last = names.length > 2 ? names.pop() : undefined;
  return [
    `Try the team; the plan is approved, start now. Make one task for each agent: ${names.join(" and ")} at the same time${last ? `, and ${last} only after them (addBlockedBy)` : ""}.`,
    "Each one only reads this project and says what it found in up to 5 lines.",
  ].join(" ");
}

export interface Filters {
  agent?: string;
  task?: string;
  provider?: string;
  model?: string;
  kind?: string;
  status?: string;
}
export type Line = AgentEvent & { who?: Execution };

/** The events of these runs, the newest first. With `every`, also what is of no run. */
export function timeline(events: AgentEvent[], runs: Run[], f: Filters, every = false): Line[] {
  const byId = new Map(runs.map((r) => [r.id, r]));
  const lines = events.flatMap((e): Line[] => {
    if (e.kind === "registered") return every ? [e] : [];
    const of = byId.get(e.run);
    return of ? [{ ...e, who: e.agent ? of.agents.find((a) => a.id === e.agent) : of.lead }] : [];
  });
  const taskOf = (l: Line) => (l.kind === "task" || l.kind === "dropped" || l.kind === "held" ? l.task : l.who?.on);
  const fits = (l: Line) =>
    (!f.task || taskOf(l) === f.task) && (!f.kind || l.kind === f.kind) && (!f.agent || (l.who?.name ?? l.agent) === f.agent) && (!f.provider || l.who?.provider === f.provider) && (!f.model || l.who?.model === f.model) && (!f.status || l.who?.status === f.status);
  return lines.filter(fits).reverse();
}

/** A node of the drawing: its circle, and the text at its right. */
export const NODE = { r: 34, text: 240 };
const CELL = { w: 352, h: 172, /** From the left of its cell to the middle of the circle. */ x: 58, /** From the left of the cell to the free way down, before the circle. */ way: 6 };
/** Room for "first", "then" and "last". */
const STEPS = 84;
export interface Point {
  x: number;
  y: number;
}
export interface Edge {
  /** None: from who coordinates. */
  from?: number;
  to: number;
  d: string;
  /** Where it goes down past the rows between its ends. */
  way?: { x: number; rows: number[] };
}
/**
 * Where the circles go: who coordinates on top, the parts below, each under what it needs. `needs`: for each part, the
 * positions of those that come before it. What needs nothing comes from who coordinates.
 */
export function placeRun(needs: number[][]) {
  const depths = needs.map(() => 0);
  // A circle would never settle: no chain is longer than the parts there are.
  for (let round = 0; round < needs.length; round++) needs.forEach((of, i) => of.forEach((n) => (depths[i] = Math.min(needs.length - 1, Math.max(depths[i]!, depths[n]! + 1)))));
  const layers = [...new Set(depths)].sort((a, b) => a - b).map((d) => depths.flatMap((x, i) => (x === d ? [i] : [])));
  const perRow = Math.max(1, Math.min(4, layers.length > 1 ? Math.max(...layers.map((l) => l.length)) : Math.ceil(Math.sqrt(needs.length * 1.5))));
  const rows = layers.flatMap((l) => Array.from({ length: Math.ceil(l.length / perRow) }, (_, i) => l.slice(i * perRow, (i + 1) * perRow)));
  const left = layers.length > 1 ? STEPS : 0;
  // A row with fewer is centered.
  const at = (count: number, i: number, row: number): Point => ({ x: left + ((perRow - count) / 2 + i) * CELL.w + CELL.x, y: NODE.r + 10 + (row + 1) * CELL.h });
  const top = at(1, 0, -1);
  const nodes = needs.map(() => top);
  const rowOf = needs.map(() => 0);
  rows.forEach((r, y) => r.forEach((i, x) => ((nodes[i] = at(r.length, x, y)), (rowOf[i] = y))));

  const reach = NODE.r + 6;
  const curve = (a: Point, b: Point) => `C${a.x} ${(a.y + b.y) / 2 + 18} ${b.x} ${(a.y + b.y) / 2 - 18} ${b.x} ${b.y}`;
  const link = (from: number | undefined, to: number): Edge => {
    const [a, b] = [from === undefined ? top : nodes[from]!, nodes[to]!];
    const [first, last] = [from === undefined ? -1 : rowOf[from]!, rowOf[to]!];
    const [out, into] = [{ x: a.x, y: a.y + reach }, { x: b.x, y: b.y - reach }];
    if (last === first + 1) return { from, to, d: `M${out.x} ${out.y}${curve(out, into)}` };
    // Past the rows between them, where none of them has a circle or a text. The two sides are always free.
    const [low, high] = [Math.min(first + 1, last), Math.max(first, last - 1)];
    const between = Array.from({ length: high - low + 1 }, (_, i) => low + i);
    const free = (x: number) => between.every((r) => rows[r]!.every((i) => x < nodes[i]!.x - reach || x > nodes[i]!.x + NODE.r + NODE.text));
    const ways = Array.from({ length: perRow * 2 + 1 }, (_, i) => left + (i * CELL.w) / 2 + CELL.way).filter(free);
    const x = ways.reduce((best, w) => (Math.abs(w - b.x) < Math.abs(best - b.x) ? w : best));
    const [enter, leave] = [{ x, y: a.y + CELL.h - reach }, { x, y: b.y - CELL.h + reach }];
    return { from, to, d: `M${out.x} ${out.y}${curve(out, enter)}V${leave.y}${curve(leave, into)}`, way: { x, rows: between } };
  };
  const edges = needs.flatMap((of, i) => (of.length ? of.map((n) => link(n, i)) : [link(undefined, i)]));
  const steps = layers.length > 1 ? layers.map((l, i) => ({ y: nodes[l[0]!]!.y, word: i === 0 ? "first" : i === layers.length - 1 ? "last" : "then" })) : [];
  return { top, nodes, edges, steps, width: left + perRow * CELL.w + CELL.way * 2, height: NODE.r * 2 + 20 + rows.length * CELL.h };
}

/** Whether a conversation on this model runs on DeepSeek (crates/domain/src/model.rs). */
export const onDeepSeek = (model: string) => /^(deepclaude|deepseek)\b/.test(model.toLowerCase());
/** Whether the conversation can call it. */
export const inReach = (role: Role, deepseek: boolean) => role.standing === "ready" || (deepseek && role.standing === "deepseek");

/** How many parts stand in each way, for one line. */
export function tally(looks: Look[]) {
  const count = (...of: Look[]) => looks.filter((l) => of.includes(l)).length;
  return { done: count("ok"), working: count("running", "quiet"), waiting: count("waiting"), next: count("pending", "blocked"), failed: count("error", "timeout"), stopped: count("stopped", "lost"), resumable: count("resumable") };
}

/** What a part is doing, in a few words: its last action while it runs. */
export function lineOf(part: Part, parts: Part[], active: boolean, now: number): Seen & { text: string } {
  const { look, text } = seenPart(part, parts, active, now);
  const last = part.agents.at(-1);
  const took = last?.endedAt ? elapsed(last.endedAt - last.startedAt) : undefined;
  if (look === "running" && last?.status === "running") return { look, text: last.log.at(-1)?.text ?? "starting…" };
  if (look === "waiting") return { look, text: `needs ${last?.why ?? "you"}` };
  if (look === "ok") return { look, text: text ?? (took ? `done in ${took}` : "done") };
  if (look === "blocked") return { look, text: `starts after ${openNeeds(part, parts).map((p) => `#${p.number}`).join(" and ")}` };
  if (look === "resumable") return { look, text: "cut short · can be resumed" };
  if (look === "error") return { look, text: took ? `failed after ${took}` : "failed" };
  return { look, text: text ?? { pending: "not started yet", timeout: "out of time", stopped: "stopped", lost: "not followed" }[look as string] ?? look };
}
