import { describe, expect, test } from "bun:test";
import { LogStream } from "../lib/logs.js";
import { themes } from "../theme.js";
import { BLOCK_PREVIEW, detailLines, listRows, logsRows } from "./logsRows.js";

/** A stream that read these lines from a process, without starting one. */
function streamWith(lines: string[]): LogStream {
  const s = new LogStream("x", false, "/", () => {});
  (s as unknown as { push(text: string): void }).push(`${lines.join("\n")}\n`);
  return s;
}

describe("log detail view", () => {
  const text = (r: { segs: { text: string }[] }) => r.segs.map((s) => s.text).join("");

  test("expands the JSON of the line and keeps its stack trace", () => {
    const s = streamWith(["12:00:00 ok", 'Error: boom {"order":42,"items":[1,2]}', "    at job (file:///app/src/x.ts:10:5)"]);
    const lines = detailLines(s, 1);
    expect(lines).toContain("Error: boom");
    expect(lines).toContain('  "order": 42,');
    expect(lines.at(-1)).toContain("x.ts:10:5");
  });

  test("a long line is wrapped instead of cut, with the buttons in the header", () => {
    const long = "ERROR " + "x".repeat(250) + " END";
    const s = streamWith([long]);
    const rows = logsRows(s, { errorsOnly: false, scroll: 0, focused: true, detail: 0 }, 80, 20, "/", themes[0]!);
    expect(rows.length).toBe(20);
    expect(text(rows[0]!)).toContain("detail");
    expect(rows[0]!.segs.some((seg) => (seg as { action?: string }).action === "logs:copy")).toBe(true);
    expect(rows.slice(1).map(text).join("")).toContain("END");
  });

  test("without detail the list shows as before", () => {
    const s = streamWith(["a", "b"]);
    const rows = logsRows(s, { errorsOnly: false, scroll: 0, focused: true }, 80, 5, "/", themes[0]!);
    expect(text(rows[0]!)).not.toContain("detail");
  });
});

describe("log blocks", () => {
  test("an entry with a stack trace is one block; the next entry starts another", () => {
    const s = streamWith(["12:00:00 ok", "12:00:01 ERROR TypeError: x\n    at a.ts:1\n    at b.ts:2", "12:00:02 next"]);
    expect(s.lines.map((l) => l.block)).toEqual([1, 2, 2, 2, 3]);
    expect(s.blockRange(3)).toEqual([1, 4]);
    expect(detailLines(s, 3)).toEqual(["12:00:01 ERROR TypeError: x", "    at a.ts:1", "    at b.ts:2"]);
  });

  test("process output: stack and indented lines join the line above", () => {
    const s = streamWith(["Error: boom\n    at x.ts:1\n  continued\nnext line"]);
    expect(s.lines.map((l) => l.block)).toEqual([1, 1, 1, 2]);
  });

  test("the list cuts long blocks, alternates the background and clicks open the whole block", () => {
    const stack = Array.from({ length: 10 }, (_, i) => `    at f${i}.ts:${i}`).join("\n");
    const s = streamWith(["12:00:00 ok", `12:00:01 ERROR boom\n${stack}`, "12:00:02 after"]);
    const rows = listRows(s, false);
    const boom = rows.filter((r) => r.start === 1);
    expect(boom.length).toBe(BLOCK_PREVIEW + 1);
    expect(boom.at(-1)!.more).toBe(11 - BLOCK_PREVIEW);
    expect(rows.map((r) => r.nth)).toEqual([0, 1, 1, 1, 1, 2]);
    expect(boom.every((r) => r.level === "error")).toBe(true);
    const printed = logsRows(s, { errorsOnly: false, scroll: 0, focused: true }, 80, 10, "/", themes[0]!);
    const actions = printed.slice(1).map((r) => r.action).filter(Boolean);
    expect(actions.filter((a) => a === "logs:sel:1").length).toBe(BLOCK_PREVIEW + 1);
    expect(printed[1]!.bg).not.toBe(printed[2]!.bg); // zebra between blocks
  });

  test("errors only keeps whole blocks with an error or warning", () => {
    const s = streamWith(["12:00:00 ok", "12:00:01 ERROR boom\n    at a.ts:1", "12:00:02 WARN slow"]);
    expect([...new Set(listRows(s, true).map((r) => r.start))]).toEqual([1, 3]);
  });
});
