import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { Database } from "bun:sqlite";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { segsWidth } from "../../text/segments.js";
import { themeByName } from "../../theme.js";
import { readerKeys } from "../input/reader.js";
import { readerLayout, readerMaxScroll, readerRows, shownPages } from "./reader.js";

// A tiny index with the tables phx reads (knowledge/phx_knowledge/store.py: docs, pages).
const dir = mkdtempSync(join(tmpdir(), "phx-reader-"));
const before = process.env.PHX_KNOWLEDGE_INDEX;

beforeAll(() => {
  const db = new Database(join(dir, "index.sqlite"));
  db.run("CREATE TABLE docs (id INTEGER PRIMARY KEY, slug TEXT, path TEXT, title TEXT, author TEXT, sha TEXT, pages INTEGER)");
  db.run("CREATE TABLE pages (doc_id INTEGER, page INTEGER, text TEXT)");
  db.run("INSERT INTO docs VALUES (1, 'js', '/x/js.pdf', 'JavaScript Guide', 'Flanagan', 's', 3)");
  db.run("INSERT INTO docs VALUES (2, 'one', '/x/one.pdf', 'One Column', '', 's', 4)");
  db.run("INSERT INTO pages VALUES (2, 1, 'a'), (2, 2, ?), (2, 3, 'c'), (2, 4, 'd')", [Array.from({ length: 50 }, (_, i) => `l${i}`).join("\n")]);
  db.run("INSERT INTO pages VALUES (1, 1, 'left page text'), (1, 2, 'right page text'), (1, 3, ?)", [Array.from({ length: 80 }, (_, i) => `line ${i}`).join("\n")]);
  db.close();
  process.env.PHX_KNOWLEDGE_INDEX = dir;
});

afterAll(() => {
  if (before === undefined) delete process.env.PHX_KNOWLEDGE_INDEX;
  else process.env.PHX_KNOWLEDGE_INDEX = before;
  rmSync(dir, { recursive: true, force: true });
});

const ctx = (chatOuterW: number, chatH = 40): any => ({ t: themeByName("onyx"), chatOuterW, chatH });
const text = (rows: ReturnType<typeof readerRows>) => rows.map((r) => r.segs.map((s) => s.text).join(""));

describe("book reader layout", () => {
  test("a wide terminal opens the book in two pages, turned two at a time", () => {
    const l = readerLayout(236, 40);
    expect(l.spread).toBe(true);
    expect(l.step).toBe(2);
    expect(l.colW).toBeLessThanOrEqual(96);
    expect(l.pad * 2 + l.width).toBeLessThanOrEqual(236 - 4);
  });

  test("a narrow one shows a single page", () => {
    const l = readerLayout(100, 40);
    expect(l.spread).toBe(false);
    expect(l.step).toBe(1);
  });

  test("the text gets every row but the reader's own chrome", () => {
    expect(readerLayout(236, 40).room).toBe(35);
  });
});

describe("book reader rows", () => {
  test("two pages side by side, each with its number, filling the pane height", () => {
    const o = { kind: "reader" as const, slug: "js", page: 1, scroll: 0, index: 0 };
    const rows = readerRows(o, ctx(236));
    const lines = text(rows);
    expect(rows.length).toBe(40);
    expect(lines[0]).toContain("JavaScript Guide");
    expect(lines[0]).toContain("pages 1–2 of 3");
    expect(lines.some((l) => l.includes("left page text") && l.includes("│") && l.includes("right page text"))).toBe(true);
    expect(lines.some((l) => l.includes("— 1 —") && l.includes("— 2 —"))).toBe(true);
    expect(rows.some((r) => r.segs.some((s) => s.action === "readernext:2"))).toBe(true);
    expect(rows.some((r) => r.segs.some((s) => s.action === "readermention:2"))).toBe(true);
    for (const r of rows) expect(segsWidth(r.segs)).toBeLessThanOrEqual(236 - 4);
  });

  test("the last page of a book stands alone, and scrolls when it is long", () => {
    const o = { kind: "reader" as const, slug: "js", page: 3, scroll: 0, index: 0 };
    const l = readerLayout(236, 40);
    expect(shownPages(o, l)).toEqual([3]);
    expect(readerMaxScroll(o, 236, 40)).toBe(80 - l.room);
    expect(text(readerRows(o, ctx(236)))[0]).toContain("page 3 of 3");
  });

  test("without a book it lists them", () => {
    const lines = text(readerRows({ kind: "reader", page: 1, scroll: 0, index: 0 }, ctx(236)));
    expect(lines.some((l) => l.includes("JavaScript Guide") && l.includes("3 p."))).toBe(true);
  });
});

describe("book reader arrows", () => {
  // A narrow pane: one page at a time, 35 text rows; page 2 of "one" has 50 lines.
  const geo = { chatOuterW: 100, chatH: 40 };
  const press = (o: any, k: Record<string, boolean>) => {
    let next: any = o;
    const ctl: any = { view: { setOverlay: (v: any) => (next = v) }, core: { notice: () => {} } };
    readerKeys(ctl, o, "", k as any, geo);
    return next;
  };
  const at = (page: number, scroll = 0) => ({ kind: "reader" as const, slug: "one", page, scroll, index: 0 });

  test("↓ on a page that fits turns to the next one", () => {
    expect(press(at(1), { downArrow: true })).toMatchObject({ page: 2, scroll: 0 });
  });

  test("↓ scrolls a long page before turning it", () => {
    expect(press(at(2), { downArrow: true })).toMatchObject({ page: 2, scroll: 1 });
    expect(press(at(2, 15), { downArrow: true })).toMatchObject({ page: 3, scroll: 0 });
  });

  test("↑ at the top goes back to the end of the previous page", () => {
    expect(press(at(3), { upArrow: true })).toMatchObject({ page: 2, scroll: 15 });
    expect(press(at(2, 15), { upArrow: true })).toMatchObject({ page: 2, scroll: 14 });
  });

  test("the arrows stop at the first and the last page", () => {
    expect(press(at(1), { upArrow: true })).toEqual(at(1));
    expect(press(at(4), { downArrow: true })).toEqual(at(4));
  });
});
