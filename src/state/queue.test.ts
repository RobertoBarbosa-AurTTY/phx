import { describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { rewindPoint } from "../claude/history.js";
import type { SessionEvent } from "../claude/session.js";
import { type Action, newTab, reducer } from "./reducer.js";
import type { AppState, Tab } from "./types.js";

const base: AppState = { tabs: [{ ...newTab("/work/a"), id: "a" }], active: 0, theme: "x", sidebar: true, effort: "high", details: false, commands: [], redact: true, tickets: true, prune: true };
const run = (...actions: Action[]): Tab => actions.reduce(reducer, base).tabs[0]!;
const ev = (event: SessionEvent): Action => ({ type: "session", tabId: "a", event });
const queue = (text: string): Action => ({ type: "queue", tabId: "a", item: { text } });
const sent: Action = { type: "queue-sent", tabId: "a", index: 0, uuid: "u1" };
const remove: Action = { type: "queue-remove", tabId: "a", index: 0 };
const hold: Action = { type: "hold", tabId: "a", on: true };
const texts = (tab: Tab) => tab.blocks.map((b) => (b.kind === "user" ? b.text : b.kind));

describe("the queue during a turn", () => {
  test("a message taken in becomes part of the conversation", () => {
    const tab = run(queue("one"), sent, ev({ type: "delivered", id: "u1" }));
    expect([texts(tab), tab.queue]).toEqual([["one"], []]);
  });

  test("removing one already sent waits for the cancel; if Claude had read it, it stays", () => {
    expect(run(queue("one"), sent, remove).queue).toMatchObject([{ dropped: true }]);
    expect(run(queue("one"), sent, remove, ev({ type: "cancelled", id: "u1", ok: true })).queue).toEqual([]);
    expect(texts(run(queue("one"), sent, remove, ev({ type: "cancelled", id: "u1", ok: false }), ev({ type: "delivered", id: "u1" })))).toEqual(["one"]);
  });

  test("a stop holds the queue, and what was taken back is only queued", () => {
    const tab = run(queue("one"), sent, hold, ev({ type: "cancelled", id: "u1", ok: true }));
    expect([tab.held, tab.queue]).toEqual([true, [{ text: "one", sent: undefined }]]);
    expect(run(hold).held).toBe(false);
    expect(run(queue("one"), hold, remove).held).toBe(false);
  });

  test("a process that ends had not read it: it is queued again", () => {
    expect(run(queue("one"), sent, ev({ type: "exit", code: 0 })).queue).toEqual([{ text: "one", sent: undefined }]);
  });
});

describe("editing a sent prompt", () => {
  const dir = mkdtempSync(join(tmpdir(), "phx-rewind-"));
  const line = (type: string, uuid: string, parentUuid: string | null) => JSON.stringify({ type, uuid, parentUuid });
  writeFileSync(join(dir, "s.jsonl"), [line("user", "q1", null), line("assistant", "a1", "q1"), line("attachment", "x", "a1"), line("user", "q2", "x"), line("user", "cut", null)].join("\n"));

  test("goes back to the answer before it", () => {
    expect(rewindPoint("/", "s", "q2", dir)).toBe("a1");
    expect(rewindPoint("/", "s", "q1", dir)).toBeNull();
  });

  test("says when it cannot be told", () => {
    expect([rewindPoint("/", "s", "gone", dir), rewindPoint("/", "s", "cut", dir), rewindPoint("/", "none", "q1", dir)]).toEqual([undefined, undefined, undefined]);
    rmSync(dir, { recursive: true, force: true });
  });

  test("the prompt and what followed leave the screen", () => {
    const sentTwice: Action[] = [{ type: "send", tabId: "a", text: "one" }, ev({ type: "init", sessionId: "s", model: "m", mcpServers: [], slashCommands: [] }), { type: "send", tabId: "a", text: "two" }];
    const before = run(...sentTwice);
    const tab = reducer({ ...base, tabs: [before] }, { type: "rewind", tabId: "a", blockId: before.blocks[1]!.id, to: "a1" }).tabs[0]!;
    expect([tab.blocks.length, tab.sessionId, tab.rewindTo]).toEqual([1, "s", "a1"]);
  });
});
