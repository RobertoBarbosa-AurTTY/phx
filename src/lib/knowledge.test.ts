import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { Database } from "bun:sqlite";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { findLibraryRefs, libraryBook, libraryBooks, libraryPage } from "./knowledge.js";
import { linkify } from "./sourceRefs.js";
import { pageLines } from "../ui/overlays/reader.js";

let dir: string;
const saved = process.env.PHX_KNOWLEDGE_INDEX;

beforeAll(() => {
  // The same tables knowledge/phx_knowledge/store.py writes (docs and pages are the contract).
  dir = mkdtempSync(join(tmpdir(), "phx-knowledge-"));
  const db = new Database(join(dir, "index.sqlite"));
  db.run("CREATE TABLE docs (id INTEGER PRIMARY KEY, slug TEXT, path TEXT, title TEXT, author TEXT, sha TEXT, pages INTEGER)");
  db.run("CREATE TABLE pages (doc_id INTEGER, page INTEGER, text TEXT)");
  db.run("INSERT INTO docs VALUES (1, 'ddia', '/x/ddia.pdf', 'Designing Data-Intensive Applications', 'Kleppmann', 's', 2)");
  db.run("INSERT INTO pages VALUES (1, 1, 'Reliable, Scalable and Maintainable'), (1, 2, 'line one\n\n\nline two')");
  db.close();
  process.env.PHX_KNOWLEDGE_INDEX = dir;
});

afterAll(() => {
  if (saved === undefined) delete process.env.PHX_KNOWLEDGE_INDEX;
  else process.env.PHX_KNOWLEDGE_INDEX = saved;
  rmSync(dir, { recursive: true, force: true });
});

describe("library index", () => {
  test("lists books and reads a page", () => {
    expect(libraryBooks().map((b) => b.slug)).toEqual(["ddia"]);
    expect(libraryBook("ddia")?.pages).toBe(2);
    expect(libraryPage("ddia", 1)).toBe("Reliable, Scalable and Maintainable");
    expect(libraryPage("ddia", 9)).toBeUndefined();
    expect(libraryPage("nope", 1)).toBeUndefined();
  });

  test("finds citations only for books in the index", () => {
    const refs = findLibraryRefs("see library:ddia#p2 and library:unknown#p4.");
    expect(refs).toEqual([{ slug: "ddia", page: 2, start: 4, end: 19 }]);
  });

  test("linkify turns a citation into a reader link", () => {
    const segs = linkify([{ text: "read library:ddia#p1 now", fg: "#fff" }], "/", "#00f");
    expect(segs.map((s) => s.text)).toEqual(["read ", "library:ddia#p1", " now"]);
    expect(segs[1]!.action).toBe("book:1:ddia");
    expect(segs[1]!.underline).toBe(true);
  });
});

describe("reader", () => {
  test("wraps long lines and keeps one blank line between paragraphs", () => {
    expect(pageLines("line one\n\n\nline two", 40)).toEqual(["line one", "", "line two"]);
    const wrapped = pageLines("alpha beta gamma delta", 11);
    expect(wrapped.length).toBeGreaterThan(1);
    expect(wrapped.every((l) => l.length <= 11)).toBe(true);
  });
});
