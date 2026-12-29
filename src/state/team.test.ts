import { describe, expect, test } from "bun:test";
import { turnBlocks } from "../claude/edits.js";
import type { SessionEvent } from "../claude/session.js";
import { themes } from "../theme.js";
import { buildChat } from "../view/chatRows.js";
import { teamBar, teamRows } from "../view/teamRows.js";
import { newTab, reducer } from "./reducer.js";
import { QUIET_MS, agentsRunning } from "./team.js";
import type { AppState, Tab, TeamBlock } from "./types.js";

const start = (id: string, background = true): SessionEvent => ({ type: "agent-started", id, name: `n-${id}`, task: `task ${id}`, background });
const progress = (id: string, actions: number): SessionEvent => ({ type: "agent-progress", id, doing: `step ${actions}`, actions });
const text = (key: string): SessionEvent => ({ type: "text-delta", key, text: key });
const done: SessionEvent = { type: "result", isError: false, text: "", sessionId: "s", usage: {} };
const base: AppState = { tabs: [{ ...newTab("/work/a"), id: "a" }], active: 0, theme: "x", sidebar: true, effort: "high", details: false, commands: [], redact: true, tickets: true, prune: true };
const run = (tab: Tab, ...events: SessionEvent[]) => events.reduce((s, event) => reducer(s, { type: "session", tabId: "a", event }), { ...base, tabs: [tab] }).tabs[0]!;
const after = (...events: SessionEvent[]) => run(base.tabs[0]!, ...events);
const teams = (tab: Tab) => tab.blocks.filter((b): b is TeamBlock => b.kind === "team");
const plain = (rows: { segs: { text: string }[] }[]) => rows.map((r) => r.segs.map((s) => s.text).join("")).join("\n");
const view = { frame: "*", expanded: new Set<string>() };

describe("agents of a conversation", () => {
  test("started together, one block; after another message, a new one", () => {
    const tab = after(start("1"), text("x"), start("2"));
    expect(teams(tab).map((b) => b.agents.length)).toEqual([2]);
    const asked = reducer({ ...base, tabs: [tab] }, { type: "send", tabId: "a", text: "more" }).tabs[0]!;
    expect(teams(run(asked, start("3"))).map((b) => b.agents.length)).toEqual([2, 1]);
  });

  test("the end of the turn ends the ones it waited for, not the ones in the background", () => {
    const tab = after(start("1", false), start("2"), done);
    expect(teams(tab)[0]!.agents.map((a) => a.status)).toEqual(["stopped", "running"]);
    expect(agentsRunning(tab)).toBe(true);
    expect(agentsRunning(run(tab, { type: "exit", code: 0 }))).toBe(false);
  });

  test("the report comes after the state, and the first end counts", () => {
    const [a] = teams(after(start("1"), progress("1", 1), { type: "agent-ended", id: "1", status: "ok" }, { type: "agent-ended", id: "1", status: "ok", report: "found it" }))[0]!.agents;
    expect(a).toMatchObject({ status: "ok", report: "found it", actions: 1 });
  });

  test("the answer that goes on after the call is still one, on screen and to undo", () => {
    const tab = after(text("before"), start("1"), text("after"));
    expect(turnBlocks(tab.blocks, "before").map((b) => b.id)).toEqual(["before", "after"]);
    const screen = plain(buildChat(tab, 90, themes[0]!, { ...view, details: false }).rows);
    expect(screen.indexOf("after")).toBeGreaterThan(0);
    expect(screen.indexOf("after")).toBeLessThan(screen.indexOf("Team"));
  });
});

describe("agents in the terminal", () => {
  const tab = after(start("1"), progress("1", 1), start("2"), progress("2", 7));
  const [team] = teams(tab);
  const now = team!.agents[1]!.lastAt;

  test("each one with its last action; open, with all of them", () => {
    const closed = plain(teamRows(team!, 90, themes[0]!, view, now));
    expect(closed).toContain("2 running");
    expect(closed).toContain("7 actions");
    expect(closed).toContain("step 7");
    expect(plain(teamRows(team!, 90, themes[0]!, { ...view, expanded: new Set(["group:agent:1"]) }, now))).toMatch(/\d\d:\d\d:\d\d {2}step 1/);
  });

  test("quiet for long is said, in the block and in the bar", () => {
    const later = now + QUIET_MS + 5;
    expect(plain(teamRows(team!, 90, themes[0]!, view, later))).toContain("no new action for 1m30 · last: step 7");
    expect(plain(teamBar(tab, 90, themes[0]!, "*", later))).toContain("2 agents working");
    expect(teamBar(run(tab, { type: "exit", code: 0 }), 90, themes[0]!, "*")).toEqual([]);
  });

  test("no row is wider than the pane", () => {
    for (const cols of [40, 80])
      for (const r of [...teamRows(team!, cols, themes[0]!, view, now), ...teamBar(tab, cols, themes[0]!, "*", now)]) expect(Bun.stringWidth(plain([r]))).toBeLessThanOrEqual(cols);
  });
});
