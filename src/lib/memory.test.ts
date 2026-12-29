import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { memoryPrompt, readSession, recordTurn, saveState, sessionNames } from "./memory.js";
import { listSessionNotes } from "./sessionNotes.js";

const root = mkdtempSync(join(tmpdir(), "phx-memory-"));
const before = process.env.CTUI_MEMORY;
beforeAll(() => {
  process.env.CTUI_MEMORY = root;
});
afterAll(() => {
  if (before === undefined) delete process.env.CTUI_MEMORY;
  else process.env.CTUI_MEMORY = before;
  rmSync(root, { recursive: true, force: true });
});

const turn = { cwd: "/work/app", sessionId: "abc-1", model: "sonnet", files: [] as string[] };

describe("memory", () => {
  test("the turns of a conversation go into one note, which the history reads", () => {
    recordTurn({ ...turn, requests: ["fix the login"], answer: "fixed", files: ["auth.ts"] }, new Date(2026, 11, 28, 10, 0));
    recordTurn({ ...turn, requests: ["and the logout"], answer: "done too" }, new Date(2026, 11, 28, 10, 5));
    const [name, ...others] = sessionNames(turn.cwd);
    expect(others).toEqual([]);
    const note = readSession(turn.cwd, name!);
    for (const piece of ["# fix the login", "trocas: 2", "and the logout", "auth.ts"]) expect(note).toContain(piece);
    expect(listSessionNotes()).toMatchObject([{ id: "abc-1", title: "fix the login", project: "/work/app", started: "2026-12-28T10:00", turns: 2 }]);
  });

  test("a new conversation is told where we stopped, per project", () => {
    saveState(turn.cwd, { goal: "ship the login", done: "form", pending: "tests" });
    const prompt = memoryPrompt(turn.cwd);
    for (const piece of ["ship the login", "tests", "fix the login", "done too"]) expect(prompt).toContain(piece);
    expect(memoryPrompt("/work/other")).not.toContain("ship the login");
    expect(memoryPrompt("/work/other")).toContain("nothing recorded");
  });

  test("secrets are masked before they reach the disk", () => {
    const key = `sk-ant-api03-${"a1B2c3D4".repeat(10)}`;
    const path = recordTurn({ ...turn, sessionId: "s2", requests: [`use ${key}`], answer: key });
    expect(readFileSync(path, "utf8")).not.toContain(key);
    expect(readFileSync(saveState(turn.cwd, { goal: key, done: "", pending: "" }), "utf8")).not.toContain(key);
  });

  test("only names of the folder are opened", () => {
    expect(readSession(turn.cwd, "../estado.md")).toBe("");
  });
});
