import { expect, test } from "bun:test";
import type { SessionEvent } from "../claude/session.js";
import { type Action, newTab, reducer } from "./reducer.js";
import type { AppState, Tab } from "./types.js";

const base: AppState = { tabs: [{ ...newTab("/work/a"), id: "a" }], active: 0, theme: "x", sidebar: true, effort: "high", details: false, commands: [], redact: true, tickets: true, prune: true };
const run = (...actions: Action[]): Tab => actions.reduce(reducer, base).tabs[0]!;
const ev = (event: SessionEvent): Action => ({ type: "session", tabId: "a", event });
const ask = (id: string): Action => ev({ type: "permission", requestId: id, toolName: "Agent", toolUseId: id, input: {} });
// A request only comes while a turn runs.
const turn = ev({ type: "init", sessionId: "s", model: "m", mcpServers: [], slashCommands: [] });
const answer: Action = { type: "permission-done", tabId: "a", allowed: true };

test("a request that comes while another is on screen waits for its turn", () => {
  const two = run(ask("1"), ask("2"), ask("3"));
  expect(two.permission?.requestId).toBe("1");
  expect(run(ask("1"), ask("2"), answer).permission?.requestId).toBe("2");
  expect(run(ask("1"), ask("2"), ask("3"), answer, answer).permission?.requestId).toBe("3");
  expect(run(ask("1"), ask("2"), answer, answer).permission).toBeUndefined();
});

test("the end of the turn or of the process drops what was waiting", () => {
  for (const end of [ev({ type: "result", isError: false, text: "", sessionId: "s", usage: {} }), ev({ type: "exit", code: 0 })]) {
    const tab = run(turn, ask("1"), ask("2"), end);
    expect([tab.permission, tab.waiting]).toEqual([undefined, undefined]);
  }
});
