/**
 * The engine of phx-web: phx's own controller (phoenix-a/src/ui/app/controller.ts) running without a
 * terminal. Sessions, permissions, queue, flows, tickets, logs and commands are the terminal's code;
 * here is only what turns its state into patches for the page and the page's requests into its calls.
 *
 * It listens on a socket file that only this user can open; Next (src/lib/engine-client.ts) starts it and
 * talks to it. Nothing in phx's folder is changed. Runs with Bun: bun run engine/server.ts
 */
import { chmodSync, existsSync, mkdirSync, readFileSync, renameSync, statSync, unlinkSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import { Writable } from "node:stream";
import type { AppInfo, Ask, Block, Command, LogLine, LogsInfo, Overlay, Patch, TabInfo, TicketRow } from "../src/lib/engine";

// Read by phx's hooks: this is the web, which can play videos.
process.env.PHX_WEB = "1";
const PHX = process.env.PHX_DIR ?? join(homedir(), "phoenix-a");
const SOCKET = process.argv[2];
if (!SOCKET) throw new Error("usage: bun run engine/server.ts <socket file>");
const HOME = process.env.PHX_CWD ?? homedir();
/** With no page open and nothing running, the engine ends after this long. */
const IDLE_MS = 30 * 60_000;

if (await fetch("http://phx/health", { unix: SOCKET } as RequestInit).then((r) => r.ok, () => false)) {
  console.log("another engine is already running");
  process.exit(0);
}

// ---- phx's modules. The terminal may be open too: the tabs of the web are kept in web.json, not in its config.json.
const CONFIG_LINE = 'join(configDir, "config.json")';
Bun.plugin({
  name: "phx-web config",
  setup(build) {
    build.onLoad({ filter: /phoenix-a\/src\/lib\/system\.ts$|\/src\/lib\/system\.ts$/ }, ({ path }) => {
      const code = readFileSync(path, "utf8");
      if (!code.includes(CONFIG_LINE)) throw new Error(`${path} changed: phx-web no longer knows where phx keeps its config`);
      return { contents: code.replace(CONFIG_LINE, 'join(configDir, "web.json")'), loader: "ts" };
    });
  },
});
const phx = (file: string): Promise<any> => import(join(PHX, "src", file));
const lib = (name: string): Promise<any> => import(Bun.resolveSync(name, PHX));
const [{ createElement, useLayoutEffect }, { render }] = await Promise.all([lib("react"), lib("ink")]);
const system = await phx("lib/system.ts");
const { useController } = await phx("ui/app/controller.ts");
const { newTab, reducer, tabModel } = await phx("state/reducer.ts");
const { isWorking } = await phx("state/team.ts");
const { runAction } = await phx("ui/input/actions.ts");
const { submit } = await phx("ui/input/composer.ts");
const { overlayKeys } = await phx("ui/input/overlayKeys.ts");
const { pickModel } = await phx("ui/input/models.ts");
const { fileSuggestions } = await phx("ui/input/suggestions.ts");
const { LOCAL_COMMANDS, CLAUDE_COMMANDS } = await phx("ui/app/commands.ts");
const { MODEL_CHOICES, ORCHESTRATOR, isOrchestrator, unavailable } = await phx("providers/models.ts");
const { imageRoots } = await phx("providers/index.ts");
const { isGrokModel } = await phx("providers/grok.ts");
const { deepseekPeak, isDeepseekModel, normalizeModelId } = await phx("providers/deepseek.ts");
const { isFreeModel } = await phx("providers/sandbase.ts");
const { economyOn } = await phx("providers/orchestrator.ts");
const { resolveImage } = await phx("lib/imagePreview.ts");
const { replyFromBlock } = await phx("lib/reply.ts");
const { freeDailyLimit, freeQuota, freeWarnAt } = await phx("lib/freeQuota.ts");
const { DANGER_LABEL } = await phx("lib/alwaysAsk.ts");
const { scoreboard } = await phx("lib/testRunner.ts");
const { TRIGGER_LABEL } = await phx("lib/flows.ts");
const { formatDuration, shortWhen, ticketStats } = await phx("lib/tickets.ts");
const { historyToday } = await phx("lib/history.ts");
const { transcriptUsage } = await phx("claude/history.ts");
const { savedMessages } = await phx("claude/saved.ts");
const { allConversations, searchConversations } = await phx("claude/allHistory.ts");
const { editableField, withEditedField } = await phx("claude/edits.ts");

// ---- the state it starts with: the terminal's settings, the web's own tabs
const readJson = (file: string): any => {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return {};
  }
};
const terminalConfig = join(system.configDir, "config.json");
const settings = readJson(terminalConfig);
const own = readJson(join(system.configDir, "web.json"));
const isDir = (d: string) => existsSync(d) && statSync(d).isDirectory();
const folders: string[] = [...new Set([...(own.tabs ?? [HOME])])].filter((d): d is string => typeof d === "string" && isDir(d)).slice(0, 9);
let initial: any = {
  tabs: (folders.length ? folders : [homedir()]).map((d) => newTab(d, ORCHESTRATOR)),
  active: 0,
  theme: settings.theme ?? "onyx",
  sidebar: true,
  sidebarMini: false,
  redact: settings.redact ?? true,
  defaultModel: ORCHESTRATOR,
  effort: settings.effort ?? "low",
  details: settings.details ?? false,
  commands: settings.commands ?? own.commands ?? [],
  limits: settings.limits,
  agent: settings.agent,
  tickets: settings.tickets ?? true,
  prune: settings.prune ?? true,
  freeUsed: freeQuota().total,
};
for (const tab of initial.tabs) {
  const sessionId = own.tabSessions?.[tab.cwd];
  const messages = sessionId ? savedMessages(tab.cwd, sessionId) : [];
  if (messages.length) initial = reducer(initial, { type: "open-conversation", tabId: tab.id, sessionId, messages, usage: transcriptUsage(tab.cwd, sessionId) });
}

/** A setting changed here goes to the terminal's config too, alone: the rest of that file is the terminal's. */
const SHARED = ["effort", "agent", "redact", "tickets", "prune", "details"] as const;
let shared: Record<string, unknown> = Object.fromEntries(SHARED.map((k) => [k, initial[k]]));
function shareSettings(state: any) {
  const changed = SHARED.filter((k) => state[k] !== shared[k]);
  if (!changed.length) return;
  shared = Object.fromEntries(SHARED.map((k) => [k, state[k]]));
  try {
    const all = existsSync(terminalConfig) ? JSON.parse(readFileSync(terminalConfig, "utf8")) : {};
    for (const k of changed) all[k] = state[k];
    const draft = `${terminalConfig}.${process.pid}.tmp`;
    writeFileSync(draft, JSON.stringify(all, null, 2));
    renameSync(draft, terminalConfig);
  } catch (error) {
    console.error("could not share the settings with the terminal:", error);
  }
}

// ---- phx's controller, with nothing drawn
let ctl: any;
function Engine() {
  const now = useController(initial);
  ctl = now;
  useLayoutEffect(() => {
    shareSettings(now.core.state);
    publish();
  });
  return null;
}
const nowhere = () => Object.assign(new Writable({ write: (_c, _e, done) => done() }), { columns: 100, rows: 40, isTTY: false }) as unknown as NodeJS.WriteStream;

// ---- phx's state → what the page shows
const cut = (s: string, max = 20_000) => (s.length > max ? `${s.slice(0, max)}\n… (${s.length - max} more characters)` : s);
const cutInput = (input: Record<string, unknown>) => Object.fromEntries(Object.entries(input ?? {}).map(([k, v]) => [k, typeof v === "string" ? cut(v) : v]));

/** Pictures sent from the page: the thumbnail object that travels in the chat block leads back to the file. */
const pictures = new Map<string, { mime: string; data: Buffer }>();
const pictureOf = new WeakMap<object, string>();

const wired = new WeakMap<object, Block>();
function wireBlock(b: any): Block {
  let w = wired.get(b);
  if (!w) {
    if (b.kind === "tool") {
      const { snapshot, startedAt: _s, expanded: _e, agent: _a, model: _m, ...rest } = b;
      w = { ...rest, input: cutInput(b.input), ...(b.result !== undefined && { result: cut(b.result) }), undoable: b.status === "ok" && !b.undone && snapshot?.after !== undefined };
    } else if (b.kind === "user") w = { ...b, images: b.images?.map((t: object) => pictureOf.get(t) ?? "") };
    else if (b.kind === "shell") w = { ...b, output: cut(b.output) };
    // The terminal's icons are of a Nerd Font, which the browser does not have.
    else if (b.kind === "notice") w = { ...b, text: b.text.replace(/[\u{E000}-\u{F8FF}\u{F0000}-\u{10FFFD}]\s*/gu, "") };
    else w = b;
    wired.set(b, w!);
  }
  return w!;
}

const modelsNow = () => MODEL_CHOICES.map((m: any) => ({ ...m, unavailable: unavailable(m.group) }));
let models: { at: number; list: AppInfo["models"] } = { at: 0, list: [] };

const modelNow = (): string | undefined => tabModel(ctl.core.tab, ctl.core.state, ctl.agents.activeAgent?.model);
function deepseekInfo(balance?: number): AppInfo["deepseek"] {
  const { peak, until } = deepseekPeak();
  return { balance, peak, until: until.toISOString() };
}
function appInfo(): AppInfo {
  const { state } = ctl.core;
  const model = modelNow();
  if (Date.now() - models.at > 10_000) models = { at: Date.now(), list: modelsNow() };
  const active = ctl.agents.activeAgent;
  return {
    tabs: state.tabs.map((t: any) => ({ id: t.id, name: t.name, cwd: system.tildePath(t.cwd), busy: t.busy, unread: !!t.unread, asking: !!t.permission })),
    active: state.active,
    effort: state.effort,
    agent: { id: active?.id ?? "", name: active?.name ?? "Default" },
    details: state.details,
    redact: state.redact,
    limits: isGrokModel(model) ? state.grokLimits : isDeepseekModel(model) || isFreeModel(model) ? undefined : state.limits,
    deepseek: isDeepseekModel(model) ? deepseekInfo(state.deepseekBalance?.usd) : undefined,
    free: isFreeModel(model) ? { used: state.freeUsed ?? 0, limit: freeDailyLimit(), warnAt: freeWarnAt() } : undefined,
    economy: isOrchestrator(model) && economyOn(state.limits),
    models: models.list,
    sync: ctl.sync.syncStatus,
  };
}
function tabInfo(): TabInfo {
  const { tab: t } = ctl.core;
  const model = modelNow() ?? "";
  const p = t.permission;
  return {
    id: t.id, cwd: system.tildePath(t.cwd), name: t.name, branch: t.branch, sessionId: t.sessionId, busy: t.busy, thinking: t.thinking, mode: t.mode,
    model, modelLabel: MODEL_CHOICES.find((m: any) => m.id === model)?.label ?? system.shortModel(model),
    permission: p && {
      requestId: p.requestId, toolName: p.toolName, input: p.input, description: p.description, danger: p.danger && DANGER_LABEL[p.danger], editable: editableField(p.input, p.toolName),
      diff: t.blocks.find((b: any) => b.kind === "tool" && b.id === p.toolUseId)?.diff,
    },
    queue: t.queue.filter((q: any) => !q.dropped).map((q: any) => ({ text: q.display ?? q.text, aside: !!q.aside, editable: !q.images?.length && !q.reply })), held: !!t.held,
    tasks: t.tasks.map((x: any) => ({ content: x.content, status: x.status })),
    contextUsed: t.contextUsed, contextWindow: t.contextWindow,
    tokensIn: t.tokensIn, tokensOut: t.tokensOut, cacheRead: t.cacheRead,
    since: t.busy ? t.blocks.findLast((b: any) => b.kind === "user")?.at : undefined,
    files: t.contextFiles,
    mcp: t.mcp.map((m: any) => ({ name: m.name, status: m.status })),
    costUsd: t.costUsd,
  };
}
/** phx reads the solution as the scope of a ticket that has none. */
const scopeOf = (t: any): string => (/^\*\*(Solution|Reason):\*\*/.test(t.scope ?? "") ? "" : (t.scope ?? ""));
const ticketRow = (t: any): TicketRow => ({
  id: t.id, title: t.title, status: t.status, scope: scopeOf(t), result: t.result ?? "", opened: shortWhen(t.created),
  closed: t.status === "open" ? undefined : shortWhen(t.delivered ?? t.updated), duration: t.minutes === undefined ? undefined : formatDuration(t.minutes),
});
function overlayInfo(): Overlay | null {
  const o = ctl.view.overlay;
  switch (o?.kind) {
    case "prompt": {
      const secret = ["secret", "deepseek-key", "sandbase-key"].includes(o.purpose);
      return { kind: "prompt", title: o.title, secret, value: secret ? "" : o.editor.value, error: o.error };
    }
    case "agent-edit":
      return { kind: "file", label: o.ce.label, text: o.ce.editor.value, note: false, agent: o.back === "agents" };
    case "note-edit":
      return { kind: "file", label: o.title, text: o.ce.editor.value, error: o.error, note: true, busy: o.busy, canRestore: o.before !== undefined };
    case "flows":
      return { kind: "flows", list: ctl.flows.flows.map((f: any) => ({ name: f.name, description: f.description, trigger: TRIGGER_LABEL[f.trigger], steps: f.steps, body: f.body, path: system.tildePath(f.path), runs: f.steps.length > 0 && f.trigger !== "always" })) };
    case "notes":
      return { kind: "notes", list: o.list.map((n: any) => ({ title: n.title })) };
    case "tickets":
      return { kind: "tickets", all: o.all };
    case "usage":
      return { kind: "usage", text: o.text, error: o.error };
    case "report":
      return { kind: "report", title: o.title, text: o.text };
    case "models":
    case "agents":
      return { kind: o.kind };
  }
  return null; // The others have their own page or panel here.
}
/** The terminal's own screen commands mean nothing here. */
const NOT_HERE = new Set(["theme", "sidebar", "quit", "nvim"]);
/** Claude Code lists these too, but outside its own screen they answer "not available" (fast, focus, release-notes), change only
 * that screen (color), or are parts of other features (the rest, and every name that starts with "__"). */
const NOT_IN_CLAUDE = new Set(["fast", "focus", "release-notes", "color", "heapdump", "auto-mode-setup", "workflow-launch-exec"]);
/** Handled by phx itself, whatever the model of the tab. */
const ANY_MODEL = new Set(["clear", "usage"]);
/** Why a command does nothing in this tab; undefined when it works. The menu leaves these out, and typing one says why. */
function noUse(name: string): string | undefined {
  if (NOT_HERE.has(name)) return `/${name} is only for the terminal`;
  if (name === "balance") return isDeepseekModel(modelNow()) ? undefined : "/balance is only for a tab with a DeepSeek model";
  if (LOCAL_COMMANDS.some((c: Command) => c.name === name) || ANY_MODEL.has(name)) return undefined;
  if (NOT_IN_CLAUDE.has(name) || name.startsWith("__")) return `/${name} does not work outside Claude Code's own screen`;
  if (isGrokModel(modelNow()) && (name in CLAUDE_COMMANDS || ctl.core.state.commands.includes(name))) return `/${name} is Claude Code's: this tab is on Grok`;
  return undefined;
}
const WEB_COMMANDS: Command[] = [
  { name: "notes", description: "notes: read, write and fix the text" },
  { name: "restart", description: "restarts phx's engine (after an update of phx)" },
];
function commandList(): Command[] {
  const known = LOCAL_COMMANDS.filter((c: Command) => !noUse(c.name));
  const names = new Set<string>([...Object.keys(CLAUDE_COMMANDS), ...ctl.core.state.commands]);
  const local = new Set<string>(LOCAL_COMMANDS.map((c: Command) => c.name));
  return [...known, ...WEB_COMMANDS, ...[...names].filter((n) => !local.has(n) && !noUse(n)).map((name) => ({ name, description: CLAUDE_COMMANDS[name] ?? "Claude Code skill / command" }))];
}
let lineCount = 0;
const lineIds = new WeakMap<object, number>();
const lineId = (l: object) => {
  if (!lineIds.has(l)) lineIds.set(l, ++lineCount);
  return lineIds.get(l)!;
};
const MAX_LINES = 1000;
function logsInfo(): { info: LogsInfo; lines: LogLine[] } | null {
  const s = ctl.logs.streamRef.current;
  if (!s) return null;
  const lines = s.lines.slice(-MAX_LINES).map((l: any) => ({ id: lineId(l), text: cut(l.text, 4000), level: l.level }));
  return { info: { spec: s.spec, live: s.live, tests: s.tests, score: s.tests ? scoreboard(s.lines.map((l: any) => l.text)) : undefined, first: lines[0]?.id ?? lineCount + 1 }, lines };
}

// ---- pages connected: each one gets only what changed since its last patch
interface Client {
  id: string;
  write: (text: string) => void;
  sent: Record<string, string>;
  tab?: string;
  blocks: Block[];
  line: number;
  focused: boolean;
}
const clients = new Set<Client>();
let lastSeen = Date.now();
let timer: ReturnType<typeof setTimeout> | undefined;
/** At most 25 patches a second, however fast the answer streams. */
function publish() {
  timer ??= setTimeout(() => {
    timer = undefined;
    if (!clients.size) return;
    const view = snapshot();
    for (const c of clients) sendPatch(c, view);
  }, 40);
}
function snapshot() {
  const logs = logsInfo();
  return {
    parts: { app: appInfo(), tab: tabInfo(), tickets: ctl.tickets.projectTickets.map(ticketRow), overlay: overlayInfo(), commands: commandList(), logs: logs?.info ?? null } as Record<string, unknown>,
    lines: logs?.lines ?? [],
    tab: ctl.core.tab.id as string,
    blocks: ctl.core.tab.blocks.map(wireBlock) as Block[],
  };
}
function sendPatch(c: Client, view: ReturnType<typeof snapshot>) {
  const patch: Record<string, unknown> = {};
  for (const [name, value] of Object.entries(view.parts)) {
    const text = JSON.stringify(value);
    if (c.sent[name] === text) continue;
    c.sent[name] = text;
    patch[name] = value;
  }
  const fresh = view.lines.filter((l) => l.id > c.line);
  if (fresh.length) {
    patch.logLines = fresh;
    c.line = fresh.at(-1)!.id;
  }
  const same = c.tab === view.tab;
  const old = same ? c.blocks : [];
  const set: [number, Block][] = [];
  const add: [number, string][] = [];
  view.blocks.forEach((b, i) => {
    const o = old[i];
    if (o === b) return;
    if (b.kind === "text" && o?.kind === "text" && o.id === b.id && b.text.length > o.text.length && b.text.startsWith(o.text)) add.push([i, b.text.slice(o.text.length)]);
    else set.push([i, b]);
  });
  if (!same || set.length || add.length || old.length !== view.blocks.length) patch.blocks = { tab: view.tab, length: view.blocks.length, set, add };
  c.tab = view.tab;
  c.blocks = view.blocks;
  if (Object.keys(patch).length) c.write(`data: ${JSON.stringify(patch satisfies Patch)}\n\n`);
}
function connect(id: string, signal: AbortSignal): Response {
  const encoder = new TextEncoder();
  let client: Client;
  let beat: ReturnType<typeof setInterval>;
  const leave = () => {
    clearInterval(beat);
    clients.delete(client);
    lastSeen = Date.now();
    seeFocus();
  };
  const stream = new ReadableStream({
    start(controller) {
      const write = (text: string) => {
        try {
          controller.enqueue(encoder.encode(text));
        } catch {
          leave();
        }
      };
      client = { id, write, sent: {}, blocks: [], line: 0, focused: false };
      clients.add(client);
      beat = setInterval(() => write(": still here\n\n"), 15_000);
      signal.addEventListener("abort", leave);
      sendPatch(client, snapshot());
    },
    cancel: leave,
  });
  return new Response(stream, { headers: { "content-type": "text/event-stream", "cache-control": "no-cache, no-transform" } });
}
/** phx notifies on the desktop when nobody is looking at the tab. */
function seeFocus() {
  ctl.view.windowFocused.current = [...clients].some((c) => c.focused);
}

// ---- what the page asks for
/** Click actions of phx that need nothing from its screen. */
const ACTIONS = /^(tab:\d+|tabclose:\d+|newtab|mode|conv:(0|[\w:.-]+)|undo:[\w:.-]+|flow:(run|skip):b\d+|flowrun:\d+|flowedit:\d+|flownew|agents|agentnew|agentedit:\d+|models|tickets(:all)?|usage|logs:(clear|close|fix|investigate)|sync)$/;
const REFERENCE = /phx:\/\/conversation\/((?:grok:)?[0-9a-f-]{36})/g;
/** After phx has rendered what an action changed. */
const settle = () => new Promise((done) => setTimeout(done, 15));
class Refused extends Error {}

/** Tables only for the user: here they open in a box, out of the conversation. */
const REPORTS = new Set(["trace", "spending"]);
function report(title: string, command: string) {
  const { core, view } = ctl;
  const mine = { kind: "report", title };
  view.setOverlay(mine);
  /** Only while this box is the one open: it may have been closed before the answer came. */
  const instead = (next: unknown) => view.setOverlay((cur: unknown) => (cur === mine ? next : cur));
  const dispatch = (action: any) => (action.type === "add-report" ? instead({ ...mine, text: action.text }) : core.dispatch(action));
  const notice = (text: string, level?: string, tabId?: string) => {
    if (level !== "error") return; // "fetching…": the box says it
    instead(null);
    core.notice(text, level, tabId);
  };
  submit({ ...ctl, core: { ...core, dispatch, notice } }, { value: command, cursor: 0 });
}

async function ask(a: Ask): Promise<void> {
  const { core, view } = ctl;
  const o = view.overlay;
  if ("tab" in a && a.tab !== core.tab.id) throw new Refused("Another tab is open now. Try again.");
  switch (a.do) {
    case "submit": {
      const name = /^\/(\S+)/.exec(a.text)?.[1];
      const useless = name && noUse(name);
      if (useless) return core.notice(useless);
      if (name === "restart") {
        if (core.state.tabs.some(isWorking)) return core.notice("wait for the answer and the agents to finish before restarting", "error");
        setTimeout(shutdown, 50);
        return;
      }
      if (name === "notes") {
        const { listNotes } = await phx("lib/notes.ts");
        return view.setOverlay({ kind: "notes", index: 0, list: listNotes() });
      }
      if (name && REPORTS.has(name)) return report(name, a.text);
      const id = core.tab.id;
      // A link to a conversation tells the model where to read it.
      if (!/^[/!]/.test(a.text))
        for (const ref of new Set([...a.text.matchAll(REFERENCE)].map((m) => m[1]!))) {
          const file = allConversations().find((c: any) => c.id === ref)?.file;
          if (file) core.dispatch({ type: "add-context", tabId: id, text: `[phx://conversation/${ref} is an earlier conversation of the user. Its transcript is ${file} (JSON lines, it can be long): read the part you need.]` });
        }
      if (!a.aside) await settle();
      const images = (a.images ?? []).map((p) => {
        const thumb = { cols: 0, rows: [], width: p.width, height: p.height };
        const key = crypto.randomUUID();
        const data = Buffer.from(p.data, "base64");
        pictures.set(key, { mime: p.mime, data });
        pictureOf.set(thumb, key);
        return { mime: p.mime, data: p.data, width: p.width, height: p.height, bytes: data.length, thumb };
      });
      const quoted = a.replyTo && ctl.core.tab.blocks.find((b: any) => b.id === a.replyTo);
      const extra = { attachments: { [id]: images }, replyTo: { [id]: quoted ? replyFromBlock(quoted) : undefined }, asideOn: { [id]: !!a.aside }, editing: { [id]: a.editOf }, clearEditing: () => {}, pastes: { current: new Map() } };
      return submit({ ...ctl, view: { ...ctl.view, ...extra } }, { value: a.text, cursor: 0 });
    }
    case "interrupt":
      return ctl.sessions.interrupt(core.tab.id);
    case "unqueue": {
      // What the page counts leaves out the ones already being removed.
      const shown = core.tab.queue.flatMap((q: any, i: number) => (q.dropped ? [] : [i]));
      const index = shown[a.index];
      return index === undefined ? undefined : ctl.sessions.unqueue(core.tab.id, index);
    }
    case "resume":
      return ctl.sessions.resume(core.tab.id);
    case "permit": {
      const p = core.tab.permission;
      if (!p || p.requestId !== a.requestId) throw new Refused("This request was already answered.");
      if (a.choice !== "deny" && a.answers) return ctl.sessions.answerPermission("allow", { ...p.input, answers: a.answers });
      if (a.choice !== "deny" && a.edited !== undefined && a.edited !== editableField(p.input, p.toolName)) {
        if (!withEditedField(p.input, p.toolName, a.edited)) throw new Refused("Invalid JSON.");
        ctl.code.startCodeEdit("perm");
        await settle();
        ctl.code.setCe((ce: any) => ({ ...ce, editor: { value: a.edited, cursor: 0 } }));
        await settle();
        return ctl.code.saveCodeEdit();
      }
      return ctl.sessions.answerPermission(a.choice);
    }
    case "action":
      if (!ACTIONS.test(a.id)) throw new Refused("Unknown action.");
      return runAction(ctl, undefined, a.id);
    case "agent":
      view.setOverlay(null);
      return ctl.agents.setAgent(a.id || undefined);
    case "model":
      view.setOverlay(null);
      return pickModel(ctl, a.index);
    case "effort":
      return ctl.workspace.setEffort(a.level);
    case "ticket": {
      if (a.to === "new") return view.setOverlay({ kind: "prompt", purpose: "new-ticket", title: "Ticket title", editor: { value: "", cursor: 0 } });
      const t = ctl.tickets.allTickets.find((x: any) => x.id === a.id);
      if (!t) throw new Refused("Ticket not found.");
      return a.to === "edit" ? ctl.files.editFile(t.path, "tickets") : ctl.tickets.askTicketResult(t, a.to);
    }
    case "answer":
      if (o?.kind !== "prompt") throw new Refused("There is no question open.");
      return overlayKeys(ctl, undefined, { ...o, editor: { value: a.text, cursor: 0 } }, "", { return: true });
    case "note":
      if (o?.kind !== "notes") throw new Refused("The notes are not open.");
      return overlayKeys(ctl, undefined, { ...o, index: a.index }, a.index < 0 ? "n" : "", { return: a.index >= 0 });
    case "file": {
      if (o?.kind !== "agent-edit" && o?.kind !== "note-edit") throw new Refused("There is no file open.");
      const edited = { ...o, ce: { ...o.ce, editor: { value: a.text, cursor: 0 } } };
      if (o.kind === "agent-edit") return a.what === "save" ? ctl.files.saveFile(edited) : ctl.files.closeFile(o);
      const key = { save: ["s", { ctrl: true }], fix: ["r", { ctrl: true }], restore: ["z", { ctrl: true }], close: ["", { escape: true }] }[a.what];
      // Closing throws away what was not saved, as the page says before it does.
      return overlayKeys(ctl, undefined, a.what === "close" ? { ...o, ce: { ...o.ce, editor: { value: o.ce.original, cursor: 0 } } } : edited, key[0], key[1]);
    }
    case "close":
      return view.setOverlay(null);
    case "investigate": {
      const lines = ctl.logs.streamRef.current?.lines ?? [];
      const selected = lines.findIndex((l: object) => lineIds.get(l) === a.line);
      if (selected < 0) throw new Refused("This line is no longer in the log.");
      ctl.logs.setLogsView((v: any) => ({ ...v, selected }));
      await settle();
      return ctl.logs.investigate();
    }
    case "open": {
      const found = allConversations().find((c: any) => c.id === a.id);
      if (!found) throw new Refused("This conversation is no longer saved on this machine.");
      // Of another folder: it opens in that folder's tab.
      if (found.cwd !== core.tab.cwd) {
        const problem = ctl.workspace.addTab(found.cwd);
        if (problem) throw new Refused(problem);
        await settle();
      }
      ctl.workspace.openConversation(found.id);
      await settle();
      // Claude and Grok cannot continue each other's: the tab takes the model of the one opened.
      const grok = found.agent === "grok";
      // One of DeepSeek goes on in DeepSeek, on the model that answered last ("deepseek/…" is SandBase's free one).
      const deepseek = found.agent === "deepseek" ? (found.model.includes("/") ? "free" : normalizeModelId(found.model)) : undefined;
      const wanted = deepseek ?? (!!isGrokModel(modelNow()) !== grok ? (grok ? "grok" : ORCHESTRATOR) : undefined);
      if (ctl.core.tab.sessionId === found.id && wanted && wanted !== modelNow()) ctl.workspace.setModel(wanted);
      return;
    }
    case "focus": {
      for (const c of clients) if (c.id === a.client) c.focused = a.on;
      seeFocus();
      if (a.on && core.tab.unread) core.dispatch({ type: "set-unread", tabId: core.tab.id, unread: false });
      return;
    }
    default:
      throw new Refused("Unknown request.");
  }
}

/** What the page's panels read about the folder of the tab in use. */
function read(what: string, query = ""): unknown {
  const { tab } = ctl.core;
  if (what === "conversations") return { cwd: tab.cwd, open: tab.sessionId, list: query ? searchConversations(query) : allConversations() };
  // The absolute folders of the open tabs: the only ones a page may ask to read from disk.
  if (what === "folders") return ctl.core.state.tabs.map((t: any) => t.cwd);
  if (what === "agents") {
    ctl.agents.reloadAgents();
    return ctl.agents.agents.map((a: any) => ({ ...a, path: system.tildePath(a.path) }));
  }
  if (what === "history") {
    const closed = [...ctl.tickets.historyTickets].sort((a: any, b: any) => (b.delivered ?? b.updated).localeCompare(a.delivered ?? a.updated));
    return {
      ...historyToday(), project: ctl.tickets.project, stats: ticketStats(closed),
      tickets: closed.map((t: any) => ({ id: t.id, title: t.title, status: t.status, closed: shortWhen(t.delivered ?? t.updated), minutes: t.minutes, scope: scopeOf(t), result: t.result ?? "" })),
    };
  }
  return undefined;
}

// ---- the server
let turn: Promise<unknown> = Promise.resolve();
async function handle(req: Request): Promise<Response> {
  const url = new URL(req.url);
  lastSeen = Date.now();
  switch (`${req.method} ${url.pathname}`) {
    case "GET /health":
      return Response.json({ ok: true });
    case "GET /events":
      return connect(url.searchParams.get("client") ?? "", req.signal);
    case "GET /files":
      return Response.json(fileSuggestions(url.searchParams.get("q") ?? "", await system.projectFiles(ctl.core.tab.cwd)).map((f: { label: string }) => f.label.slice(1)));
    case "GET /read": {
      const data = read(url.searchParams.get("what") ?? "", url.searchParams.get("q") ?? "");
      return data === undefined ? new Response(null, { status: 404 }) : Response.json(data);
    }
    case "GET /image": {
      const sent = pictures.get(url.searchParams.get("id") ?? "");
      if (sent) return new Response(new Uint8Array(sent.data), { headers: { "content-type": sent.mime } });
      const { tab } = ctl.core;
      const path = resolveImage(url.searchParams.get("src") ?? "", imageRoots(tab.cwd, tab.sessionId));
      return path ? new Response(Bun.file(path)) : new Response(null, { status: 404 });
    }
    case "POST /ask": {
      const wanted = (await req.json()) as Ask;
      // One at a time, each seeing what the one before changed.
      const mine = turn.then(async () => {
        await ask(wanted);
        await settle();
      });
      turn = mine.catch(() => {});
      try {
        await mine;
        return Response.json({ ok: true });
      } catch (error) {
        if (!(error instanceof Refused)) console.error(wanted.do, error);
        return Response.json({ error: error instanceof Refused ? error.message : "phx could not do this." }, { status: error instanceof Refused ? 409 : 500 });
      }
    }
  }
  return new Response(null, { status: 404 });
}

let closing = false;
function shutdown() {
  if (closing) return;
  closing = true;
  ctl.logs.stopLogs();
  ctl.sessions.stopAll();
  try {
    unlinkSync(SOCKET!);
  } catch {}
  // The sessions get a moment to end by themselves.
  setTimeout(() => process.exit(0), 300);
}
process.on("SIGTERM", shutdown);
process.on("SIGINT", shutdown);
process.on("unhandledRejection", (error) => console.error("unhandled:", error));

const app = render(createElement(Engine), { stdout: nowhere(), stderr: nowhere(), stdin: process.stdin, patchConsole: false, exitOnCtrlC: false });
// Ink draws an error on its own screen, which here is nowhere: say it in the log and end, instead of staying up without a controller.
app.waitUntilExit().catch((error: unknown) => {
  console.error("phx's controller failed:", error);
  process.exit(1);
});
while (!ctl) await settle();

mkdirSync(dirname(SOCKET), { recursive: true });
if (existsSync(SOCKET)) unlinkSync(SOCKET);
const umask = process.umask(0o177);
Bun.serve({ unix: SOCKET, idleTimeout: 0, fetch: handle } as any);
process.umask(umask);
chmodSync(SOCKET, 0o600);
console.log(`phx engine ready: ${SOCKET} · ${basename(PHX)} · pid ${process.pid}`);

setInterval(() => {
  const busy = ctl.core.state.tabs.some(isWorking) || ctl.logs.streamRef.current?.live;
  if (!clients.size && !busy && Date.now() - lastSeen > IDLE_MS) shutdown();
}, 60_000);
