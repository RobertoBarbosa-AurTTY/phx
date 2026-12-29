/** The agents at work, in the terminal: their block in the chat and the bar above the input. */
import { isQuiet, runningAgents } from "../state/team.js";
import type { AgentRun, Tab, TeamBlock } from "../state/types.js";
import { clock, elapsed, pad2 } from "../lib/format.js";
import { type Row, type Seg, fit, sanitize, segsWidth, wrapRows } from "../text/segments.js";
import type { Theme } from "../theme.js";
import { I } from "../ui/icons.js";

const line = (s: string) => sanitize(s).replace(/\s+/g, " ").trim();
const plural = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;

/** `left`, cut if needed, and `right` against the edge. */
function spread(left: Seg[], right: Seg[], cols: number, bg: string): Seg[] {
  return [...fit(left, Math.max(0, cols - segsWidth(right) - 1), bg), { text: " " }, ...right];
}

/** What it is doing, or how it ended. */
export function doing(a: AgentRun, now: number): string {
  const last = a.log.at(-1)?.text;
  if (a.status === "running") return isQuiet(a, now) ? `no new action for ${elapsed(now - a.lastAt)}${last ? ` · last: ${last}` : ""}` : (last ?? "starting…");
  return a.report?.split("\n").find((l) => l.trim()) ?? { ok: "done", error: "failed", stopped: "stopped" }[a.status];
}

export function teamRows(b: TeamBlock, cols: number, t: Theme, o: { frame: string; expanded: Set<string>; selected?: string }, now = Date.now()): Row[] {
  const count = (test: (a: AgentRun) => boolean) => b.agents.filter(test).length;
  const totals: [number, string, string][] = [
    [count((a) => a.status === "running" && !isQuiet(a, now)), "running", t.accent],
    [count((a) => isQuiet(a, now)), "quiet", t.yellow],
    [count((a) => a.status === "ok"), "done", t.green],
    [count((a) => a.status === "error"), "failed", t.red],
    [count((a) => a.status === "stopped"), "stopped", t.dim],
  ];
  const right = totals.filter(([n]) => n).flatMap(([n, label, fg], i): Seg[] => [...(i ? [{ text: " · ", fg: t.dim }] : []), { text: `${n} ${label}`, fg }]);
  const rows: Row[] = [{ segs: spread([{ text: ` ${I.agent} `, fg: t.accent }, { text: "Team", fg: t.white, bold: true }, { text: `  ${plural(b.agents.length, "agent")}`, fg: t.dim }], [...right, { text: " " }], cols, t.toolBg), bg: t.toolBg }];
  for (const a of b.agents) {
    const action = `group:agent:${a.id}`;
    const open = o.expanded.has(action);
    const bg = o.selected === action ? t.selected : t.toolBg;
    const quiet = isQuiet(a, now);
    const [icon, fg] = quiet ? [I.alert, t.yellow] : a.status === "running" ? [o.frame, t.accent] : a.status === "ok" ? [I.done, t.green] : a.status === "error" ? [I.error, t.red] : ["–", t.dim];
    rows.push(
      {
        segs: spread(
          [{ text: ` ${open ? "▾" : "▸"} `, fg: t.purple }, { text: `${icon} `, fg }, { text: line(a.name), fg: t.white, bold: true }, { text: `  ${line(a.task)}`, fg: t.text }],
          [{ text: `${plural(a.actions, "action")} · ${elapsed((a.endedAt ?? now) - a.startedAt)} `, fg: t.dim }],
          cols,
          bg,
        ),
        bg,
        action,
      },
      { segs: fit([{ text: "     " }, { text: line(doing(a, now)), fg: quiet ? t.yellow : a.status === "error" ? t.red : t.dim }], cols, bg), bg, action },
    );
    if (!open) continue;
    for (const l of a.log) {
      const at = new Date(l.at);
      rows.push({ segs: fit([{ text: `     ${clock(at)}:${pad2(at.getSeconds())}  `, fg: t.dim }, { text: line(l.text), fg: t.text }], cols, t.codeBg), bg: t.codeBg, action });
    }
    if (a.report) rows.push(...wrapRows([{ text: sanitize(a.report).trim(), fg: t.text }], cols, { first: [{ text: "     " }], rest: [{ text: "     " }], bg: t.codeBg }).map((r) => ({ ...r, action })));
  }
  return rows;
}

/** One line above the input while agents work, whatever part of the chat is on screen. Click: go to them. */
export function teamBar(tab: Tab, cols: number, t: Theme, frame: string, now = Date.now()): Row[] {
  const running = runningAgents(tab);
  // The one that may need a look comes first.
  const byNews = running.toSorted((a, b) => Number(isQuiet(b, now)) - Number(isQuiet(a, now)) || b.lastAt - a.lastAt);
  const [first] = byNews;
  if (!first) return [];
  const left: Seg[] = [{ text: `  ${frame} `, fg: t.accent }, { text: `${plural(running.length, "agent")} working`, fg: t.white, bold: true }];
  for (const a of byNews) left.push({ text: `  ·  ${line(a.name)}: ${line(doing(a, now))}`, fg: isQuiet(a, now) ? t.yellow : t.dim });
  return [{ segs: spread(left, [{ text: "esc stops  ", fg: t.dim }, { text: "see ↑  ", fg: t.accent }], cols, t.toolBg), bg: t.toolBg, action: `seeteam:${first.id}` }];
}
