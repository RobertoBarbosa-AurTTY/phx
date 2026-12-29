import { describe, expect, test } from "bun:test";
import type { Ticket } from "../lib/tickets.js";
import type { Tab } from "../state/types.js";
import { themeByName } from "../theme.js";
import { segsWidth } from "../text/segments.js";
import { ago, buildSidebar } from "./sidebarRows.js";

const tab = (): Tab => ({
  id: "t",
  cwd: "/tmp",
  name: "tmp",
  blocks: [],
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
});

const ticket = (id: number, status: Ticket["status"], title: string): Ticket => ({
  id,
  uid: `u${id}`,
  title,
  status,
  project: "p",
  created: "",
  updated: "",
  scope: "",
  result: "",
  path: "",
});

const lines = (rows: ReturnType<typeof buildSidebar>) => rows.map((r) => r.segs.map((s) => s.text).join(""));

const conv = (id: string, title: string, minutesAgo: number) => ({ id, title, mtime: Date.now() - minutesAgo * 60_000, turns: 1 });

describe("sidebar history", () => {
  test("lists the conversations, not finished tickets, between 'new conversation' and TICKETS", () => {
    const rows = buildSidebar(
      { ...tab(), sessionId: "b" },
      { focused: false, cursor: 0, tickets: [ticket(3, "open", "Do X")], conversations: [conv("a", "Fix the login", 5), conv("b", "Restyle sidebar", 90)] },
      34,
      40,
      themeByName("onyx"),
    );
    const text = lines(rows);
    const conv0 = text.findIndex((l) => l.includes("new conversation"));
    const history = text.findIndex((l) => l.includes("HISTORY"));
    const pending = text.findIndex((l) => l.includes("TICKETS"));
    expect(history).toBeGreaterThan(conv0);
    expect(history).toBeLessThan(pending);
    expect(text.find((l) => l.includes("Fix the login"))).toContain("5m");
    expect(text.find((l) => l.includes("Restyle sidebar"))).toContain("▌");
    expect(rows.find((r) => r.action === "conv:a")).toBeDefined();
    expect(rows.every((r) => segsWidth(r.segs) <= 34)).toBe(true);
  });

  test("empty: says so; more than fit: the rest become a counter", () => {
    const none = lines(buildSidebar(tab(), { focused: false, cursor: 0, conversations: [] }, 34, 40, themeByName("onyx")));
    expect(none.some((l) => l.includes("no conversations yet"))).toBe(true);
    const many = lines(
      buildSidebar(tab(), { focused: false, cursor: 0, conversations: Array.from({ length: 50 }, (_, i) => conv(String(i), `C${i}`, i)) }, 34, 30, themeByName("onyx")),
    );
    expect(many.some((l) => / \d+ more/.test(l))).toBe(true);
    expect(many.length).toBe(30);
  });
});

test("each history row has a trash button; confirming replaces the row with y/n", () => {
  const conversations = [conv("a", "Fix the login", 5), conv("b", "Restyle", 9)];
  const rows = buildSidebar(tab(), { focused: false, cursor: 0, conversations }, 34, 30, themeByName("onyx"));
  expect(rows.some((r) => r.segs.some((s) => s.action === "convdel:a"))).toBe(true);
  const asking = buildSidebar(tab(), { focused: true, cursor: 0, conversations, confirmDelete: "a" }, 34, 30, themeByName("onyx"));
  expect(lines(asking).some((l) => l.includes("Fix the login"))).toBe(false);
  expect(asking.some((r) => r.segs.some((s) => s.action === "convdel-yes:a"))).toBe(true);
  expect(lines(asking).some((l) => l.includes("Restyle"))).toBe(true);
});

test("ago", () => {
  const now = Date.now();
  expect(ago(now, now)).toBe("now");
  expect(ago(now - 5 * 60_000, now)).toBe("5m");
  expect(ago(now - 3 * 3_600_000, now)).toBe("3h");
  expect(ago(now - 2 * 86_400_000, now)).toBe("2d");
});
