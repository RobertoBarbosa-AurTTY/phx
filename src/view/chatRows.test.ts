import { describe, expect, test } from "bun:test";
import type { Block, Tab } from "../state/types.js";
import { themes } from "../theme.js";
import { editBar } from "../ui/chrome.js";
import { buildChat } from "./chatRows.js";

function tab(blocks: Block[]): Tab {
  return {
    id: "t",
    cwd: "/tmp",
    name: "tmp",
    blocks,
    busy: false,
    thinking: false,
    queue: [],
    pendingContext: [],
    mcp: [],
    slashCommands: [],
    contextFiles: [],
    tasks: [],
    tokensIn: 0,
    tokensOut: 0,
    cacheRead: 0,
    contextUsed: 0,
    contextWindow: 200_000,
    mode: "agent",
    alwaysAllow: [],
  };
}

const tool: Block = { kind: "tool", id: "tool1", name: "Read", input: {}, status: "ok", startedAt: 1, expanded: false };

describe("message selection", () => {
  test("each visible message is a reply target, in order, and a tool stays a tool", () => {
    const layout = buildChat(
      tab([
        { kind: "user", id: "u1", text: "first" },
        tool,
        { kind: "text", id: "a4", text: "message four about the cache" },
        { kind: "user", id: "u2", text: "and the other one?", reply: { blockId: "a4", author: "claude", excerpt: "message four about the cache" } },
      ]),
      80,
      themes[0]!,
      { frame: "·", details: false, expanded: new Set() },
    );
    const ids = [...layout.toolRows.keys()];
    expect(ids).toContain("msg:u1");
    expect(ids).toContain("msg:a4");
    expect(ids).toContain("msg:u2");
    expect(ids).toContain("group:tool1");
    expect(ids.indexOf("msg:u1")).toBeLessThan(ids.indexOf("msg:a4"));
    expect(ids.indexOf("msg:a4")).toBeLessThan(ids.indexOf("msg:u2"));
    const quoted = layout.rows.some((r) => r.segs.some((s) => s.text.includes("message four about the cache")));
    expect(quoted).toBe(true);
  });

  test("a side question is marked aside on the question and on the answer", () => {
    const layout = buildChat(
      tab([
        { kind: "user", id: "u1", text: "side question", aside: true },
        { kind: "text", id: "a1", text: "short answer" },
      ]),
      80,
      themes[0]!,
      { frame: "·", details: true, expanded: new Set() },
    );
    const labels = layout.rows.flatMap((r) => r.segs.map((s) => s.text));
    expect(labels).toContain(" · aside");
    expect(labels.filter((t) => t === " · aside").length).toBe(2);
  });
});

const options = { frame: "·", details: true, expanded: new Set<string>() };
const actions = (t: Tab, selected?: string) =>
  buildChat(t, 80, themes[0]!, { ...options, selected }).rows.flatMap((r) => r.segs.flatMap((s) => (s.action ? [s.action] : [])));
const textOf = (t: Tab) => buildChat(t, 80, themes[0]!, options).rows.map((r) => r.segs.map((s) => s.text).join("")).join("\n");

describe("queue", () => {
  test("each queued bubble can be edited or removed by its index; a dropped one is not drawn", () => {
    const t: Tab = { ...tab([{ kind: "user", id: "u1", text: "first" }]), busy: true, queue: [{ text: "gone", sent: "x", dropped: true }, { text: "stays" }] };
    expect(actions(t)).toEqual(expect.arrayContaining(["queue-edit:1", "queue-rm:1"]));
    expect(actions(t)).not.toContain("queue-rm:0");
    expect(textOf(t)).not.toContain("gone");
    expect(textOf(t)).toContain("1 queued");
  });

  test("a stopped queue says so and can be sent now", () => {
    const t: Tab = { ...tab([{ kind: "user", id: "u1", text: "first" }]), held: true, queue: [{ text: "later" }] };
    expect(textOf(t)).toContain("queue stopped");
    expect(actions(t)).toContain("queue-resume");
    expect(actions({ ...t, held: false })).not.toContain("queue-resume");
  });
});

describe("editing a sent message", () => {
  const sent: Block = { kind: "user", id: "u1", text: "first", uuid: "abc" };

  test("edit shows on the selected bubble with a uuid, only while idle", () => {
    expect(actions(tab([sent]), "msg:u1")).toContain("edit:u1");
    expect(actions(tab([sent]))).not.toContain("edit:u1");
    expect(actions({ ...tab([sent]), busy: true }, "msg:u1")).not.toContain("edit:u1");
    expect(actions(tab([{ kind: "user", id: "u1", text: "first" }]), "msg:u1")).not.toContain("edit:u1");
  });
});

describe("edit bar", () => {
  test("the whole warning is readable on a narrow chat, with one cancel", () => {
    const rows = editBar(44, themes[0]!);
    const text = rows.map((r) => r.segs.map((s) => s.text).join("")).join(" ");
    expect(text).toContain("changed");
    expect(text).toContain("stay");
    expect(rows.flatMap((r) => r.segs).filter((s) => s.action === "unedit").length).toBe(1);
  });
});
