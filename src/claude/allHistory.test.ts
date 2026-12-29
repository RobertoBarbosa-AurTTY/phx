import { afterAll, beforeAll, expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { carriedOver, loadConversation, saveConversation, supersede } from "../lib/conversations.js";
import { allConversations, searchConversations } from "./allHistory.js";
import { listConversations } from "./history.js";

const root = mkdtempSync(join(tmpdir(), "phx-conversations-"));
const before = process.env.CTUI_MEMORY;
beforeAll(() => {
  process.env.CTUI_MEMORY = root;
});
afterAll(() => {
  if (before === undefined) delete process.env.CTUI_MEMORY;
  else process.env.CTUI_MEMORY = before;
  rmSync(root, { recursive: true, force: true });
});

const user = (text: string) => ({ role: "user" as const, text });
const answer = (text: string) => ({ role: "assistant" as const, text });

test("lists and searches what phx kept, of every folder and every model", () => {
  saveConversation({ id: "c1", cwd: "/work/a", model: "sonnet", messages: [user("Configuração do deploy"), answer("feito")] });
  saveConversation({ id: "d1", cwd: "/work/a", model: "deepseek-flash", messages: [user("oi")] });
  saveConversation({ id: "grok:g1", cwd: "/work/b", model: "grok", messages: [user("erro no login\nmais"), answer("rode o deploy de novo")] });
  expect(allConversations(true).map((c) => [c.id, c.agent, c.title, c.cwd]).sort()).toEqual([
    ["c1", "claude", "Configuração do deploy", "/work/a"],
    ["d1", "deepseek", "oi", "/work/a"],
    ["grok:g1", "grok", "erro no login", "/work/b"],
  ]);
  expect(searchConversations("DEPLOY", true)).toHaveLength(2);
  expect(searchConversations("configuracao", true)[0]?.snippet).toContain("Configuração");
  expect(listConversations("/work/b").map((c) => [c.id, c.turns])).toEqual([["grok:g1", 1]]);
});

test("a conversation carried on under a new id replaces the old copy, and only then", () => {
  const first = [user("start"), answer("ok")];
  saveConversation({ id: "old", cwd: "/work/c", model: "sonnet", messages: first });
  saveConversation({ id: "edited", cwd: "/work/c", model: "sonnet", messages: [user("another start")] });
  supersede("/work/c", "old", "edited");
  expect(loadConversation("/work/c", "old")).toBeDefined();
  saveConversation({ id: "new", cwd: "/work/c", model: "sonnet", messages: [...first, user("go on")] });
  supersede("/work/c", "old", "new");
  expect(loadConversation("/work/c", "old")).toBeUndefined();
  expect(carriedOver(loadConversation("/work/c", "new")!)).toContain("User: start\n\nAssistant: ok\n\nUser: go on");
});

test("secrets are masked in the copy", () => {
  const key = `sk-ant-api03-${"a1B2c3D4".repeat(10)}`;
  saveConversation({ id: "s", cwd: "/work/d", model: "sonnet", messages: [user(`use ${key}`), answer(key)] });
  expect(readFileSync(loadConversation("/work/d", "s")!.file, "utf8")).not.toContain(key);
});
