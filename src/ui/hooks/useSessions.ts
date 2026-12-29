/**
 * The backend side of each tab: one Claude Code session per tab, started on
 * the first message and restarted (resuming the same conversation) when
 * settings change.
 *
 * Owns: starting/stopping sessions, sending messages (with the LGPD filter and
 * queued context), the message queue, permission answers, and turning session
 * events into reducer actions plus desktop notifications.
 *
 * Other features react to session events through `listeners` (tickets and
 * flows register there), so this hook does not depend on them.
 */
import { alwaysAsk } from "../../lib/alwaysAsk.js";
import { TEAM_PROMPT } from "../../lib/team.js";
import { radarAvailable } from "../../lib/radar.js";
import { KNOWLEDGE_PROMPT, knowledgeAvailable } from "../../lib/knowledge.js";
import { appendFileSync } from "node:fs";
import { join } from "node:path";
import { type MutableRefObject, useCallback, useEffect, useRef } from "react";
import { computeDiff } from "../../claude/diff.js";
import { editedPath, readOrNull } from "../../claude/edits.js";
import { projectDir } from "../../claude/history.js";
import { ClaudeSession, type SessionEvent, type UserContent } from "../../claude/session.js";
import { applyUsageReport } from "../../claude/streamJson.js";
import { agentsRunning, isWorking } from "../../state/team.js";
import { randomUUID } from "node:crypto";
import { rewindPoint } from "../../claude/history.js";
import { loadAgents } from "../../lib/agents.js";
import { flowsPrompt, loadFlows } from "../../lib/flows.js";
import { machineName } from "../../lib/sync.js";
import { FREE_KEY_LIMIT, freeDailyLimit, freeQuota, freeResetLabel, freeWarnAt, subscribeFreeQuota } from "../../lib/freeQuota.js";
import { recordTrace } from "../../lib/trace.js";
import { recordUsage } from "../../lib/usage.js";
import type { ImageAttachment } from "../../lib/image.js";
import { notify } from "../../lib/notify.js";
import { redact } from "../../lib/redact.js";
import { focusBackupPath, hasAsides, restoreFocusFile, snapshotFocus, withAside, withoutAsides } from "../../lib/aside.js";
import { withReply } from "../../lib/reply.js";
import { planRoll } from "../../lib/roll.js";
import { CONCISE_PROMPT, UI_PROMPT, gitBranch, hasClaudeMd } from "../../lib/system.js";
import { VIDEO_PROMPT } from "../../lib/video.js";
import { TICKETS_PROMPT } from "../../lib/tickets.js";
import { memoryPrompt, recordTurn } from "../../lib/memory.js";
import { carriedOver, loadConversation, saveConversation, supersede } from "../../lib/conversations.js";
import { canResume } from "../../claude/saved.js";
import { conversationOf } from "../../state/conversation.js";
import { type SessionExtra, tabModel } from "../../state/reducer.js";
import { freeModel, isFreeModel, sandbaseEnv, sandbaseKey } from "../../providers/sandbase.js";
import { deepseekBalance, deepseekCost, deepseekEnv, deepseekKey, deepseekModel, deepseekPeak, isDeepseekModel } from "../../providers/deepseek.js";
import { claudeModel, isOrchestrator } from "../../providers/models.js";
import { grokUsage, isGrokModel } from "../../providers/grok.js";
import { acpProviderFor, newAcpSession, sessionAgent } from "../../providers/index.js";
import { ECONOMY_AT, ORCHESTRATOR_PROMPT, WORK_PROJECT_PROMPT, economyOn } from "../../providers/orchestrator.js";
import { isWorkProject } from "../../lib/workProjects.js";
import { architecturePrompt } from "../../lib/architecture.js";
import type { ReplyRef, Tab, ToolBlock } from "../../state/types.js";
import type { Session } from "../app/types.js";
import * as ed from "../editor.js";
import { I } from "../icons.js";
import type { AppCore } from "./useAppCore.js";
import type { ViewState } from "./useViewState.js";

/** Hooks other features plug into; called from session events. */
export interface SessionListeners {
  /** A turn or tool finished: tickets may have changed on disk. */
  ticketsChanged: () => void;
  /** The tickets MCP reported something (its tool result text). */
  ticketEvent: (tabId: string, text: string) => void;
  /** A turn ended, successfully or not. */
  turnEnd: (tabId: string, ok: boolean) => void;
}

const debug = (data: unknown) => {
  if (process.env.CTUI_DEBUG) appendFileSync(process.env.CTUI_DEBUG, JSON.stringify(data) + "\n");
};

export function useSessions(core: AppCore, view: ViewState, listeners: MutableRefObject<SessionListeners>) {
  const { dispatch, stateRef, findTab, tab, state } = core;
  const sessions = useRef(new Map<string, Session>());

  /** Reloads what the sidebar shows for a tab: git branch, CLAUDE.md. */
  const refreshTab = useCallback((target: Tab) => {
    gitBranch(target.cwd).then((branch) => dispatch({ type: "set-branch", tabId: target.id, branch }));
    if (hasClaudeMd(target.cwd) && !target.contextFiles.includes("CLAUDE.md")) {
      dispatch({ type: "set-context-files", tabId: target.id, files: ["CLAUDE.md", ...target.contextFiles] });
    }
  }, []);

  /** Tells you, outside the window or tab, that Claude finished or is waiting on you. */
  function attention(target: Tab, event: SessionEvent) {
    const app = stateRef.current;
    const looking = view.windowFocused.current && app.tabs[app.active]?.id === target.id;
    if (event.type === "result" || event.type === "permission") debug({ attention: event.type, looking });
    if (looking) return;
    if (event.type === "permission") {
      const what = typeof event.input.file_path === "string" ? event.input.file_path.split("/").pop() : event.description ?? "";
      notify(`Phoenix A · ${target.name}`, `Asking permission: ${event.toolName} ${what}`.trim(), true);
      dispatch({ type: "set-unread", tabId: target.id, unread: true });
    } else if (event.type === "result") {
      const last = [...target.blocks].reverse().find((b) => b.kind === "text");
      const line = last && last.kind === "text" ? last.text.replace(/[#*`>|]/g, "").trim().split("\n")[0] ?? "" : "";
      notify(`Phoenix A · ${target.name}`, event.isError ? "Finished with an error" : line || "Answer ready");
      dispatch({ type: "set-unread", tabId: target.id, unread: true });
    } else if (event.type === "exit" && event.error) {
      notify(`Phoenix A · ${target.name}`, `Error: ${event.error}`, true);
    }
  }

  /** Whether each running session was started with the DeepClaude economy on. */
  const startedEconomy = useRef(new Map<string, boolean>());

  /** The tab's session, starting a new one (resuming its conversation) if none is running. */
  const getSession = (target: Tab): Session => {
    let s = sessions.current.get(target.id);
    // The economy turned on or off since this session started: restart it (resuming, so the
    // conversation is kept) with the routing rule and the deepseek MCP added or removed.
    const economy = economyOn(stateRef.current.limits);
    // Not while agents work: they live in that process.
    if (s?.running && !isWorking(target) && startedEconomy.current.get(target.id) !== economy) {
      s.stop();
      s = undefined;
    }
    if (!s || !s.running) {
      s?.stop();
      dispatch({ type: "agents-stopped", tabId: target.id });
      const app = stateRef.current;
      // Read the agent file now, so edits saved since the last start apply.
      const agent = app.agent ? loadAgents(target.cwd).find((a) => a.id === app.agent) : undefined;
      const model = tabModel(target, app, agent?.model);
      const dsKey = isDeepseekModel(model) ? deepseekKey() : undefined;
      const sbKey = isFreeModel(model) ? sandbaseKey() : undefined;
      // The routing is an economy: below 70% of the weekly plan DeepClaude is plain Claude.
      const orchestrated = isOrchestrator(model) && economyOn(app.limits);
      const work = orchestrated && isWorkProject(target.cwd);
      const acp = acpProviderFor(model);
      // The library MCP (knowledge/) joins every Claude session once the engine is installed and indexed.
      const library = knowledgeAvailable();
      // A work project's memory may describe its code: DeepSeek and the free model do not get it.
      const memory = !(isWorkProject(target.cwd) && (isDeepseekModel(model) || isFreeModel(model)));
      // A session the model's program no longer has goes on from phx's copy.
      const lost = target.sessionId && !canResume(target.cwd, target.sessionId) ? loadConversation(target.cwd, target.sessionId) : undefined;
      const carried = lost && memory ? carriedOver(lost) : "";
      const resumeId = lost ? undefined : target.sessionId;
      // Grok speaks ACP (`grok agent stdio`); it resumes only its own conversations.
      // Only phx-web can play a video.
      const video = process.env.PHX_WEB ? VIDEO_PROMPT : "";
      const session: Session = acp
        ? newAcpSession(acp, { cwd: target.cwd, model, resume: sessionAgent(resumeId) === acp.agent ? resumeId : undefined, effort: app.effort, instructions: [agent?.prompt, video, architecturePrompt(target.cwd), carried].filter(Boolean).join("\n\n") || undefined })
        : new ClaudeSession({
            cwd: target.cwd,
            // A Grok conversation id means nothing to Claude: it starts its own.
            resume: sessionAgent(resumeId) ? undefined : resumeId,
            resumeAt: target.rewindTo,
            model: isDeepseekModel(model) ? deepseekModel(model!) : isFreeModel(model) ? freeModel(model!) : claudeModel(model),
            env: isDeepseekModel(model) && dsKey ? deepseekEnv(model!, dsKey) : isFreeModel(model) && sbKey ? sandbaseEnv(model!, sbKey, app.prune) : undefined,
            effort: app.effort,
            chatMode: target.mode === "chat",
            appendSystemPrompt: [
              agent ? `${UI_PROMPT}\n\n${agent.prompt}` : CONCISE_PROMPT,
              app.tickets ? TICKETS_PROMPT : "",
              memory && target.mode !== "chat" ? memoryPrompt(target.cwd) : "",
              // Claude Code's own prompt says the model is Claude; under DeepSeek that is not true.
              isDeepseekModel(model) || isFreeModel(model)
                ? `The model answering here is ${isFreeModel(model) ? `${freeModel(model!)} (through SandBase)` : `DeepSeek ${deepseekModel(model!)}`}, not Claude. Claude Code is only the program you run in: never introduce yourself as Claude or Claude Code. If you say who you are, or are asked, name this model.`
                : "",
              isFreeModel(model) ? "Subagents are off on this model: do not call Agent or Task. Do the work in this session." : "",
              orchestrated ? ORCHESTRATOR_PROMPT : "",
              target.mode === "chat" || isFreeModel(model) ? "" : TEAM_PROMPT,
              work ? WORK_PROJECT_PROMPT : "",
              library ? KNOWLEDGE_PROMPT : "",
              video,
              architecturePrompt(target.cwd),
              flowsPrompt(loadFlows(target.cwd), machineName()),
              carried,
            ].filter(Boolean).join("\n\n"),
            tickets: app.tickets,
            deepseekMcp: orchestrated,
            noCodeDelegation: work,
            protectSecrets: app.redact,
            noSubagents: isFreeModel(model),
            team: !isFreeModel(model),
            memory: memory && target.mode !== "chat",
            radar: radarAvailable(),
            knowledge: library,
          });
      session.subscribe((e) => onEvent(target.id, session, e));
      sessions.current.set(target.id, session);
      startedEconomy.current.set(target.id, economy);
      s = session;
    }
    return s;
  };

  const stopSession = (tabId: string) => {
    sessions.current.get(tabId)?.stop();
    sessions.current.delete(tabId);
    dispatch({ type: "agents-stopped", tabId });
  };

  /** Session settings changed: idle sessions restart (resuming) on their next message. */
  const restartIdleSessions = () => {
    for (const x of stateRef.current.tabs) if (!isWorking(x)) stopSession(x.id);
  };

  const stopAll = () => {
    for (const s of sessions.current.values()) s.stop();
  };

  /** The text and pictures as Claude gets them: the quote, the pending notes, masked. */
  const contentOf = (target: Tab, body: string, images: ImageAttachment[], notes: string[]): UserContent => {
    let full = notes.length ? `${notes.join("\n\n")}\n\n${body}` : body;
    if (stateRef.current.redact) {
      const r = redact(full, target.cwd, true);
      full = r.text;
      if (r.count) core.notice(`${I.shield} ${r.count} sensitive item(s) masked before sending · /filter to turn off`, "info", target.id);
    }
    if (!images.length) return full;
    return [
      ...images.map((i) => ({ type: "image" as const, source: { type: "base64" as const, media_type: i.mime, data: i.data } })),
      ...(full.trim() ? [{ type: "text" as const, text: full }] : []),
    ];
  };

  /**
   * Gives the queued messages to the turn that is running, so Claude takes them in between two steps.
   * They stay in the queue until it says it did. Asides and slash commands wait for the turn to end.
   */
  const feed = (tab: Tab) => {
    const session = sessions.current.get(tab.id);
    if (!tab.busy || tab.held || !(session instanceof ClaudeSession) || !session.running || hasAsides(tab.blocks)) return;
    const index = tab.queue.findIndex((q) => !q.sent);
    const q = tab.queue[index];
    if (!q || q.aside || q.text.startsWith("/")) return;
    const uuid = randomUUID();
    session.send(contentOf(tab, withReply(q.text, q.reply), q.images ?? [], tab.pendingContext), uuid);
    dispatch({ type: "queue-sent", tabId: tab.id, index, uuid });
  };

  /** Sends a message: queued context first, secrets masked, images as content blocks. */
  /** When each tab's current turn started, for the usage history (/spending). */
  const turnStart = useRef(new Map<string, number>());
  /** What each tab asked in its current turn, and how many tools the answer used, for the call trace (/trace). */
  const turnTrace = useRef(new Map<string, { prompt: string; tools: number; uuid: string }>());
  /** A send that is still preparing (cutting asides out of the file) and has not marked the tab busy yet. */
  const inflight = useRef(new Set<string>());

  /** The daily cap is spent: say when it resets and do not start another request. */
  const freeBlocked = (target: Tab): boolean => {
    if (!isFreeModel(tabModel(target, stateRef.current)) || freeQuota().total < freeDailyLimit()) return false;
    core.notice(`free daily limit used up (${freeDailyLimit()}/${freeDailyLimit()}). Resets at ${freeResetLabel()}.`, "error", target.id);
    return true;
  };

  const send = (target: Tab, text: string, images: ImageAttachment[] = [], reply?: ReplyRef, aside = false, display?: string, replaces?: string) => {
    if (isDeepseekModel(tabModel(target, stateRef.current)) && !deepseekKey()) {
      core.notice("DeepSeek needs your API key: /deepseek opens a popup to enter it (it does not go through the chat)", "error", target.id);
      return;
    }
    if (isFreeModel(tabModel(target, stateRef.current)) && !sandbaseKey()) {
      core.notice("the free model needs the SandBase key: /sandbase opens a popup to enter it (it does not go through the chat)", "error", target.id);
      return;
    }
    if (freeBlocked(target)) return;
    if (inflight.current.has(target.id)) {
      dispatch({ type: "queue", tabId: target.id, item: { text, images, reply, aside, display } });
      return;
    }
    inflight.current.add(target.id);
    void deliver(target, text, images, reply, aside, display, replaces)
      .catch((err: unknown) => {
        const message = err instanceof Error ? err.message : String(err);
        core.notice(`could not prepare the message: ${message}`, "error", target.id);
      })
      .finally(() => inflight.current.delete(target.id));
  };

  /**
   * An in-context message first removes every aside from the screen and from
   * the JSONL, then sends. An aside is sent on the live session after the file
   * is copied.
   */
  async function deliver(target: Tab, text: string, images: ImageAttachment[], reply: ReplyRef | undefined, aside: boolean, display?: string, replaces?: string) {
    if (isDeepseekModel(tabModel(target, stateRef.current))) warnPeak(target.id);
    // An aside works by copying Claude's session file back afterwards; Grok keeps its session on its side.
    if (aside && acpProviderFor(tabModel(target, stateRef.current))) {
      core.notice("asides need a Claude session; on Grok send it as a normal message", "error", target.id);
      return;
    }
    let current = target;
    if (!aside && hasAsides(current.blocks)) {
      if (current.permission) {
        dispatch({ type: "queue", tabId: current.id, item: { text, images, reply, aside, display } });
        return;
      }
      current = await forgetAsides(current);
    }
    if (replaces) {
      const rewound = rewind(current, replaces);
      if (!rewound) return;
      current = rewound;
    }
    const modelNow = tabModel(current, stateRef.current);
    // An aside must not roll: it is about the session the user already has.
    // The next in-context message, already cleaned, rolls if that session is still too big.
    // Only the free model rolls: it has no prompt cache, so every resent token is paid again.
    // Claude and DeepSeek keep the whole session; Claude Code compacts it itself near the
    // real limit, with a far fuller summary than a roll brief (which lost most of the context).
    if (!aside && isFreeModel(modelNow)) {
      const roll = planRoll(current, false);
      if (roll) {
        stopSession(current.id);
        dispatch({ type: "roll-session", tabId: current.id, brief: roll.brief, notice: roll.notice });
        current = { ...current, sessionId: undefined, pendingContext: [roll.brief, ...current.pendingContext] };
      }
    } else if (current.sessionId && !sessionAgent(current.sessionId) && !acpProviderFor(modelNow) && canResume(current.cwd, current.sessionId)) {
      await snapshotFocus(join(projectDir(current.cwd), `${current.sessionId}.jsonl`), focusBackupPath(current.sessionId));
    }
    // The quote is an anchor for the model. The bubble keeps the question and the quote apart.
    const asked = withReply(text, reply);
    const body = aside ? withAside(asked) : asked;
    // Pending notes belong to the next in-context message. An aside leaves them queued.
    const content = contentOf(target, body, images, aside ? [] : current.pendingContext);
    const uuid = randomUUID();
    dispatch({ type: "send", tabId: current.id, text: display ?? text, images: images.length ? images.map((i) => i.thumb) : undefined, reply, aside, uuid });
    view.setScroll(0);
    turnStart.current.set(current.id, Date.now());
    turnTrace.current.set(current.id, { prompt: display ?? text, tools: 0, uuid });
    getSession(current).send(content, uuid);
  }

  /** Takes the conversation back to before the prompt `blockId`, to send it again edited. */
  const rewind = (tab: Tab, blockId: string): Tab | undefined => {
    const block = tab.blocks.find((b) => b.id === blockId);
    const no = (why: string) => void core.notice(why, "error", tab.id);
    if (block?.kind !== "user" || !block.uuid || !tab.sessionId || sessionAgent(tab.sessionId) || acpProviderFor(tabModel(tab, stateRef.current)))
      return no("this message cannot be edited: copy it and send it again");
    if (agentsRunning(tab)) return no("agents are still working: wait for them before editing a message");
    const to = rewindPoint(tab.cwd, tab.sessionId, block.uuid);
    if (to === undefined) return no("this message cannot be edited: the conversation before it is no longer there");
    stopSession(tab.id);
    dispatch({ type: "rewind", tabId: tab.id, blockId, to });
    return { ...tab, blocks: tab.blocks.slice(0, tab.blocks.indexOf(block)), sessionId: to ? tab.sessionId : undefined, rewindTo: to ?? undefined };
  };

  /** Stops the Claude process, puts the session file back, and drops the aside bubbles. */
  async function forgetAsides(tab: Tab): Promise<Tab> {
    const claudeFile = !!tab.sessionId && !sessionAgent(tab.sessionId);
    let keepSession = true;
    if (claudeFile && tab.sessionId) {
      const session = sessions.current.get(tab.id);
      if (session) {
        session.stop();
        sessions.current.delete(tab.id);
        if (session instanceof ClaudeSession) await session.whenStopped();
      }
      keepSession = await restoreFocusFile(join(projectDir(tab.cwd), `${tab.sessionId}.jsonl`), focusBackupPath(tab.sessionId));
    }
    dispatch({ type: "drop-asides", tabId: tab.id, keepSession, resetContext: claudeFile });
    return {
      ...tab,
      blocks: withoutAsides(tab.blocks),
      sessionId: keepSession ? tab.sessionId : undefined,
      contextUsed: claudeFile ? 0 : tab.contextUsed,
    };
  }

  /** Sends the next queued message of an idle tab. */
  function flushQueue(tabId: string) {
    const target = findTab(tabId);
    // A send still preparing will mark the tab busy; sending now would re-queue behind it.
    if (!target || target.busy || target.held || target.queue.length === 0 || target.queue[0]?.sent || inflight.current.has(tabId)) return;
    if (freeBlocked(target)) return;
    const [next] = target.queue;
    dispatch({ type: "dequeue", tabId });
    send(target, next!.text, next!.images, next!.reply, next!.aside, next!.display);
  }

  /** Stops the running turn of a tab (esc / ctrl+c). The queue waits, and what Claude had not taken in is taken back. */
  const interrupt = (tabId: string) => {
    const session = sessions.current.get(tabId);
    const target = findTab(tabId);
    dispatch({ type: "hold", tabId, on: true });
    // Agents ignore an interrupt and would go on spending. Ending the process is the one stop that is immediate;
    // the next message resumes the conversation.
    if (target && agentsRunning(target)) {
      remember(target, false);
      turnTrace.current.delete(tabId);
      stopSession(tabId);
      return dispatch({ type: "session", tabId, event: { type: "exit", code: null } });
    }
    session?.interrupt();
    if (session instanceof ClaudeSession) for (const q of findTab(tabId)?.queue ?? []) if (q.sent) session.cancel(q.sent);
  };

  /** Removes a queued message, taking it back from Claude when it is already there. */
  const unqueue = (tabId: string, index: number) => {
    const session = sessions.current.get(tabId);
    const sent = findTab(tabId)?.queue[index]?.sent;
    dispatch({ type: "queue-remove", tabId, index });
    if (sent && session instanceof ClaudeSession) session.cancel(sent);
  };

  /** Lets a held queue go out. */
  const resume = (tabId: string) => dispatch({ type: "hold", tabId, on: false });

  /** Answers the active tab's permission request; `updatedInput` carries your edits. */
  const answerPermission = (choice: "allow" | "always" | "deny", updatedInput?: Record<string, unknown>) => {
    const p = tab.permission;
    const s = sessions.current.get(tab.id);
    if (!p || !s) return;
    if (choice === "deny") {
      s.respond(p.requestId, { behavior: "deny", message: "The user denied this action." });
      dispatch({ type: "permission-done", tabId: tab.id, allowed: false });
    } else {
      s.respond(p.requestId, { behavior: "allow", updatedInput: updatedInput ?? p.input });
      dispatch({ type: "permission-done", tabId: tab.id, allowed: true, always: choice === "always" && !p.danger ? p.toolName : undefined });
    }
    view.setEditor(view.drafts.current.get(`${tab.id}:before-edit`) ?? ed.emptyEditor);
  };

  // Session callbacks are subscribed once per session; they reach the current
  // render's functions through this ref instead of closing over stale ones.
  // ---- DeepSeek: paid per use, so its balance and peak hours are watched.
  const peakWarned = useRef(0);
  /** Once per peak window, a note that each message costs double until it ends. */
  const warnPeak = (tabId: string) => {
    const { peak, until } = deepseekPeak();
    if (!peak || peakWarned.current === until.getTime()) return;
    peakWarned.current = until.getTime();
    const end = until.toLocaleString("en-US", { weekday: "short", hour: "2-digit", minute: "2-digit" });
    core.notice(`DeepSeek peak hours: prices are doubled until ${end}`, "info", tabId);
  };
  const lowWarned = useRef(false);
  /** Asks DeepSeek for the balance; warns once when it drops under $0.50. */
  const refreshBalance = () => {
    void deepseekBalance().then((usd) => {
      if (usd === undefined) return;
      dispatch({ type: "set-deepseek-balance", usd });
      if (usd < 0.5 && !lowWarned.current) {
        lowWarned.current = true;
        core.notice(`DeepSeek balance low: $${usd.toFixed(2)}. Top up at platform.deepseek.com/top_up`, "error");
      }
    });
  };

  const latest = useRef({ attention, send, feed, flushQueue, refreshTab, refreshBalance, notice: core.notice });
  latest.current = { attention, send, feed, flushQueue, refreshTab, refreshBalance, notice: core.notice };

  // Send the queue whenever a tab is idle with messages waiting. The timers in onEvent run before
  // React has rendered the finished turn, so they can still see the tab busy and skip it; this runs
  // after the render, with the real state.
  const idleQueues = core.state.tabs.map((x) => `${x.id}:${x.busy}:${x.held}:${x.queue.map((q) => q.sent ?? "-")}`).join();
  useEffect(() => {
    for (const x of stateRef.current.tabs) {
      if (x.busy) latest.current.feed(x);
      else if (x.queue.length) latest.current.flushQueue(x.id);
    }
  }, [idleQueues]);

  // phx keeps its own copy of what is said: on the question, on the session id and when the answer ends.
  const savedAs = useRef(new Map<string, string>());
  const turns = core.state.tabs.map((x) => `${x.id}:${x.sessionId}:${x.busy}:${x.blocks.filter((b) => b.kind === "user").length}`).join();
  useEffect(() => {
    for (const x of stateRef.current.tabs) {
      const said = conversationOf(x);
      // Nothing sent from here (only opened), or an edit whose new session has no id yet.
      if (!x.sessionId || x.rewindTo || !said) continue;
      const model = tabModel(x, stateRef.current) ?? "claude";
      try {
        saveConversation({ id: x.sessionId, cwd: x.cwd, model: isDeepseekModel(model) ? deepseekModel(model) : isFreeModel(model) ? freeModel(model) : model, messages: said });
        const before = savedAs.current.get(x.id);
        if (before && before !== x.sessionId) supersede(x.cwd, before, x.sessionId);
        savedAs.current.set(x.id, x.sessionId);
      } catch (err) {
        core.notice(`could not save the conversation: ${err instanceof Error ? err.message : String(err)}`, "error", x.id);
      }
    }
  }, [turns]);

  const onEvent = useCallback((tabId: string, session: Session, event: SessionEvent) => {
    const current = findTab(tabId);
    if (!current) return;
    const { attention, refreshTab, notice } = latest.current;
    if (event.type === "result" || event.type === "tool-result") listeners.current.ticketsChanged();

    const danger = event.type === "permission" ? alwaysAsk(event.toolName, event.input, current.cwd) : undefined;
    if (event.type === "permission" && !danger && current.alwaysAllow.includes(event.toolName)) {
      session.respond(event.requestId, { behavior: "allow", updatedInput: event.input });
      return;
    }
    attention(current, event);
    // Snapshots and diffs are taken before the edit runs, so the turn can be undone.
    const extra: SessionExtra = { danger };
    if (event.type === "assistant") {
      for (const c of event.content) {
        if (c.type !== "tool_use") continue;
        const tu = c as { id: string; name: string; input: Record<string, unknown> };
        const diff = computeDiff(current.cwd, tu.name, tu.input ?? {});
        if (diff) (extra.diffs ??= {})[tu.id] = diff;
        const path = editedPath(current.cwd, tu.name, tu.input ?? {});
        if (path) (extra.snapshots ??= {})[tu.id] = { path, before: readOrNull(path) };
      }
    }
    if (event.type === "tool-start") {
      const t = turnTrace.current.get(tabId);
      if (t) t.tools++;
    }
    if (event.type === "tool-result" && !event.isError) {
      const tool = current.blocks.find((b): b is ToolBlock => b.kind === "tool" && b.id === event.toolUseId);
      if (tool?.snapshot) extra.after = { [tool.id]: readOrNull(tool.snapshot.path) };
      if (tool?.name.startsWith("mcp__tickets__")) listeners.current.ticketEvent(tabId, event.text);
    }
    dispatch({ type: "session", tabId, event, extra });
    if (event.type === "limits") {
      dispatch({ type: "set-limits", limits: event.limits });
      return;
    }
    if (event.type === "limits-report") {
      dispatch({ type: "set-limits", limits: applyUsageReport(stateRef.current.limits, event) });
      return;
    }
    // An empty list must not wipe the commands Claude reported last time.
    if (event.type === "init" && event.slashCommands.length && event.slashCommands.join() !== stateRef.current.commands.join()) {
      dispatch({ type: "set-commands", commands: event.slashCommands });
    }

    if (event.type === "result" && event.turnTokens && isDeepseekModel(tabModel(current, stateRef.current))) {
      dispatch({ type: "add-cost", tabId, usd: deepseekCost(event.turnTokens) });
      latest.current.refreshBalance();
    }
    if (event.type === "result") {
      remember(current, !event.isError, event.text);
      logUsage(current, event);
      refreshTab(current);
      listeners.current.turnEnd(tabId, !event.isError);
      setTimeout(() => latest.current.flushQueue(tabId), 0);
    }
    if (event.type === "exit" && event.error) listeners.current.turnEnd(tabId, false);
    if (event.type === "exit" && sessions.current.get(tabId) === session && !session.running) {
      sessions.current.delete(tabId);
      setTimeout(() => latest.current.flushQueue(tabId), 0);
    }
  }, []);

  /** Adds the turn that ended to phx's memory. Asides stay out, as they do from the context. */
  function remember(target: Tab, ok: boolean, answer?: string) {
    const turn = turnTrace.current.get(target.id);
    if (!turn || !target.sessionId) return;
    const start = target.blocks.findIndex((b) => b.kind === "user" && b.uuid === turn.uuid);
    const blocks = start < 0 ? [] : target.blocks.slice(start);
    const asked = blocks.flatMap((b) => (b.kind === "user" ? [b] : []));
    if (asked[0]?.aside) return;
    const files = blocks.flatMap((b) => (b.kind === "tool" && b.snapshot && b.status !== "error" && b.snapshot.after !== undefined ? [b.snapshot.path] : []));
    try {
      recordTurn({
        cwd: target.cwd,
        sessionId: target.sessionId,
        model: tabModel(target, stateRef.current) ?? "claude",
        requests: asked.length ? asked.map((b) => b.text) : [turn.prompt],
        answer: isWorkProject(target.cwd) ? undefined : answer,
        files: [...new Set(files)],
        failed: !ok,
      });
    } catch (err) {
      core.notice(`could not save this turn to memory: ${err instanceof Error ? err.message : String(err)}`, "error", target.id);
    }
  }

  /** One line in the usage history per answer: model, tokens, price when there is one, time. */
  function logUsage(target: Tab, event: Extract<SessionEvent, { type: "result" }>) {
    const started = turnStart.current.get(target.id);
    turnStart.current.delete(target.id);
    const model = tabModel(target, stateRef.current);
    const provider = isDeepseekModel(model) ? "deepseek" : isFreeModel(model) ? "free" : isGrokModel(model) ? "grok" : "claude";
    const traced = turnTrace.current.get(target.id);
    turnTrace.current.delete(target.id);
    const per = Object.values(event.turnTokens ?? {});
    const sum = (k: "inputTokens" | "outputTokens" | "cacheReadInputTokens") => per.reduce((n, t) => n + (t[k] ?? 0), 0);
    const tokensIn = per.length ? sum("inputTokens") : (event.usage.input_tokens ?? 0);
    const tokensOut = per.length ? sum("outputTokens") : (event.usage.output_tokens ?? 0);
    const cacheRead = per.length ? sum("cacheReadInputTokens") : (event.usage.cache_read_input_tokens ?? 0);
    const row = {
      project: target.name,
      // The real Claude model (sonnet/opus), so the panel prices the orchestrator right.
      model: (provider === "claude" ? claudeModel(model) : model) ?? "claude",
      provider,
      tokens_in: tokensIn,
      tokens_out: tokensOut,
      cache_read: cacheRead,
      cost_usd: provider === "deepseek" && event.turnTokens ? deepseekCost(event.turnTokens) : provider === "free" ? 0 : null,
      duration_ms: started ? Date.now() - started : 0,
      ok: !event.isError,
    };
    recordUsage({ machine: machineName(), ...row });
    if (traced) recordTrace({ ...row, prompt: traced.prompt, answer: event.text ?? "", tools: traced.tools, cwd: target.cwd });
  }

  // ---- effects

  // Load the sidebar of every tab; stop every backend on unmount.
  useEffect(() => {
    for (const x of stateRef.current.tabs) refreshTab(x);
    const all = sessions.current;
    return () => {
      for (const s of all.values()) s.stop();
    };
  }, [refreshTab]);

  // SandBase free: the proxy counts every model call. The bar follows that number.
  useEffect(() => {
    const show = (used: number) => dispatch({ type: "set-free-used", used });
    let last = freeQuota().total;
    show(last);
    return subscribeFreeQuota((q) => {
      show(q.total);
      // A sync can jump over the mark, and can come again with the same number.
      const crossed = (mark: number) => before < mark && q.total >= mark;
      const before = last;
      last = q.total;
      const tabId = stateRef.current.tabs[stateRef.current.active]?.id;
      if (!tabId) return;
      // Key A is spent and B takes over: same conversation, the next request just uses the other key.
      if (crossed(FREE_KEY_LIMIT) && freeDailyLimit() > FREE_KEY_LIMIT) {
        latest.current.notice(`free: key A used its ${FREE_KEY_LIMIT} requests; key B takes over (${freeDailyLimit()} today in all).`, "info", tabId);
      }
      if (crossed(freeWarnAt())) latest.current.notice(`free: ${q.total} of ${freeDailyLimit()} requests today. Resets at ${freeResetLabel()}.`, "info", tabId);
    });
  }, []);

  // DeepClaude economy: say when it turns on or off (the sessions switch on their next message).
  const economy = economyOn(state.limits);
  const lastEconomy = useRef<boolean | undefined>(undefined);
  useEffect(() => {
    const was = lastEconomy.current;
    lastEconomy.current = economy;
    if (was === undefined || was === economy) return;
    const pct = Math.round((state.limits?.week ?? 0) * 100);
    latest.current.notice(
      economy
        ? `Claude week at ${pct}% (≥ ${Math.round(ECONOMY_AT * 100)}%): DeepClaude economy on, DeepSeek takes the cheap work from the next message`
        : `Claude week at ${pct}%: DeepClaude economy off, plain Claude from the next message`,
      "info",
      tab.id,
    );
  }, [economy]);

  // DeepSeek needs its live balance, so the bar shows it from the start.
  const activeModel = tabModel(tab, state);
  useEffect(() => {
    if (isDeepseekModel(activeModel)) latest.current.refreshBalance();
    // With Grok as the active tab's model, the bar shows its weekly pool from the start.
    if (isGrokModel(activeModel)) grokUsage().then((limits) => limits && dispatch({ type: "set-limits", limits }));
  }, [activeModel]);

  return { sessions, refreshTab, getSession, stopSession, restartIdleSessions, stopAll, send, flushQueue, interrupt, unqueue, resume, answerPermission, refreshBalance };
}

export type Sessions = ReturnType<typeof useSessions>;
