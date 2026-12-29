import type { Block } from "./engine";
/** What the page says of an agent: the same as the terminal (phoenix-a/src/state/team.ts and src/view/teamRows.ts), which it cannot import. */
import type { AgentRun } from "./engine";
import { elapsed } from "./format";

export const QUIET_MS = 90_000;
export const isQuiet = (a: AgentRun, now: number): boolean => a.status === "running" && now - a.lastAt >= QUIET_MS;

/** What it is doing, or how it ended. */
export function doing(a: AgentRun, now: number): string {
  const last = a.log.at(-1)?.text;
  if (a.status === "running") return isQuiet(a, now) ? `no new action for ${elapsed(now - a.lastAt)}${last ? ` · last: ${last}` : ""}` : (last ?? "starting…");
  return a.report?.split("\n").find((l) => l.trim()) ?? { ok: "done", error: "failed", stopped: "stopped" }[a.status];
}

/** What the scroll needs of the page, so it can be tested without one. */
interface Placed {
  getBoundingClientRect(): { top: number; height: number };
}

/**
 * Brings `el` to the middle of the conversation, moving only the conversation: `scrollIntoView` also moves
 * every box around it, which pushed the message box and the status bar out of place.
 */
export function centerIn(box: Placed & { scrollBy(to: { top: number }): void }, el: Placed): void {
  const outer = box.getBoundingClientRect();
  const inner = el.getBoundingClientRect();
  box.scrollBy({ top: inner.top - outer.top - (outer.height - inner.height) / 2 });
}

/** Some agent is still running, with or without an answer being written: there is something to stop. */
export const agentsAtWork = (blocks: Block[]): boolean => blocks.some((b) => b.kind === "team" && b.agents.some((a) => a.status === "running"));
