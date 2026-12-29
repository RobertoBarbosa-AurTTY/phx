/**
 * The agents a conversation started (Claude Code's subagents), as the chat shows them: a "team" block
 * where they were called, updated in place. They may outlive the turn that started them, so what stops
 * the process asks `agentsRunning` first, not only `tab.busy`.
 */
import type { SessionEvent } from "../claude/session.js";
import type { AgentRun, Block, Tab, TeamBlock } from "./types.js";

type AgentEvent = Extract<SessionEvent, { type: `agent-${string}` }>;

/** No new action for this long is worth a look. Not proof of a stall: a long test is quiet too. */
export const QUIET_MS = 90_000;
/** Actions kept per agent. */
const LOG_MAX = 20;
const REPORT_MAX = 4000;

export const runningAgents = (tab: Pick<Tab, "blocks">): AgentRun[] => tab.blocks.flatMap((b) => (b.kind === "team" ? b.agents.filter((a) => a.status === "running") : []));
export const agentsRunning = (tab: Pick<Tab, "blocks">): boolean => runningAgents(tab).length > 0;
/** Its process must not be restarted: it is answering, or agents live in it. */
export const isWorking = (tab: Pick<Tab, "blocks" | "busy">): boolean => tab.busy || agentsRunning(tab);
export const isQuiet = (a: AgentRun, now = Date.now()): boolean => a.status === "running" && now - a.lastAt >= QUIET_MS;

function mapAgents(tab: Tab, fn: (a: AgentRun) => AgentRun): Tab {
  let changed = false;
  const blocks = tab.blocks.map((b): Block => {
    if (b.kind !== "team") return b;
    const agents = b.agents.map(fn);
    if (agents.every((a, i) => a === b.agents[i])) return b;
    changed = true;
    return { ...b, agents };
  });
  return changed ? { ...tab, blocks } : tab;
}

export function teamEvent(tab: Tab, e: AgentEvent, now = Date.now()): Tab {
  const change = (fn: (a: AgentRun) => AgentRun) => mapAgents(tab, (a) => (a.id === e.id ? fn(a) : a));
  switch (e.type) {
    case "agent-started": {
      const known = tab.blocks.some((b) => b.kind === "team" && b.agents.some((a) => a.id === e.id));
      // Resumed: the same agent works again.
      if (known) return change((a) => ({ ...a, status: "running", background: e.background, startedAt: now, lastAt: now, endedAt: undefined, report: undefined }));
      const agent: AgentRun = { id: e.id, name: e.name, task: e.task, status: "running", background: e.background, startedAt: now, lastAt: now, actions: 0, log: [] };
      // One block for what was started since the user's last message.
      const at = tab.blocks.findLastIndex((b) => b.kind === "team" || b.kind === "user");
      const last = tab.blocks[at];
      if (last?.kind === "team") return { ...tab, blocks: tab.blocks.with(at, { ...last, agents: [...last.agents, agent] }) };
      const block: TeamBlock = { kind: "team", id: `team-${e.id}`, agents: [agent] };
      return { ...tab, blocks: [...tab.blocks, block] };
    }
    case "agent-progress":
      return change((a) => ({ ...a, lastAt: now, actions: Math.max(a.actions, e.actions), log: [...a.log, { at: now, text: e.doing }].slice(-LOG_MAX) }));
    case "agent-background":
      return change((a) => ({ ...a, background: true }));
    case "agent-ended":
      // It is told twice: the state first, then the report.
      return change((a) => ({ ...a, status: e.status, endedAt: a.endedAt ?? now, report: e.report?.slice(0, REPORT_MAX) ?? a.report }));
  }
}

/** Their process is gone, or (`foreground`) the turn that waited for them is over. */
export function stopAgents(tab: Tab, foreground = false): Tab {
  return mapAgents(tab, (a) => (a.status === "running" && !(foreground && a.background) ? { ...a, status: "stopped", endedAt: Date.now() } : a));
}
