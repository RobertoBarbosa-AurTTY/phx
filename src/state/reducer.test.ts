import { describe, expect, test } from "bun:test";
import type { SessionEvent } from "../claude/session.js";
import { ORCHESTRATOR } from "../providers/models.js";
import { type Action, newTab, reducer, type SessionExtra, tabModel } from "./reducer.js";
import type { AppState, Tab, ToolBlock } from "./types.js";

/** An app with one tab per name; the first is active. */
function app(...names: string[]): AppState {
  const tabs = (names.length ? names : ["a"]).map((n) => ({ ...newTab(`/work/${n}`), id: n }));
  return { tabs, active: 0, theme: "x", sidebar: true, effort: "high", details: false, commands: [], redact: true, tickets: true, prune: true };
}
const run = (state: AppState, ...actions: Action[]) => actions.reduce(reducer, state);
const ev = (event: SessionEvent, extra?: SessionExtra): Action => ({ type: "session", tabId: "a", event, extra });
/** Tab "a" after these session events. */
const after = (...events: SessionEvent[]): Tab => run(app(), ...events.map((e) => ev(e))).tabs[0]!;
const call = (id: string, name: string, input: Record<string, unknown> = {}): SessionEvent => ({ type: "assistant", content: [{ type: "tool_use", id, name, input }], streamed: true }) as SessionEvent;
const result = (toolUseId: string, text = "", isError = false): SessionEvent => ({ type: "tool-result", toolUseId, text, isError }) as SessionEvent;
const init = (model: string, sessionId = "s1"): SessionEvent => ({ type: "init", sessionId, model, mcpServers: [], slashCommands: [] }) as unknown as SessionEvent;
const done = (over: object = {}): SessionEvent => ({ type: "result", isError: false, text: "", sessionId: "s1", ...over }) as unknown as SessionEvent;
const ask = (toolUseId: string): SessionEvent => ({ type: "permission", requestId: "r1", toolName: "Bash", toolUseId, input: {} }) as unknown as SessionEvent;
const tool = (tab: Tab, id = "t1") => tab.blocks.find((b): b is ToolBlock => b.kind === "tool" && b.id === id)!;
const texts = (tab: Tab) => tab.blocks.map((b) => ("text" in b ? b.text : b.kind));

describe("tabs", () => {
  test("a new tab opens active", () => {
    const s = run(app("a"), { type: "add-tab", tab: { ...newTab("/work/b"), id: "b" } });
    expect([s.tabs.length, s.active]).toEqual([2, 1]);
  });

  test("closing keeps the same tab in front", () => {
    const s = { ...app("a", "b", "c"), active: 1 };
    const front = (closed: string) => {
      const n = run(s, { type: "close-tab", tabId: closed });
      return n.tabs[n.active]!.id;
    };
    expect([front("a"), front("c"), front("b")]).toEqual(["b", "b", "c"]);
  });

  test("closing the last of the row goes to the one before; the only one never closes", () => {
    const s = run({ ...app("a", "b"), active: 1 }, { type: "close-tab", tabId: "b" });
    expect([s.tabs.length, s.active]).toEqual([1, 0]);
    expect(run(s, { type: "close-tab", tabId: "a" })).toBe(s);
  });

  test("a tab that does not exist changes nothing", () => {
    const s = app("a", "b");
    expect(run(s, { type: "close-tab", tabId: "zzz" }, { type: "set-active", index: 9 }, { type: "set-active", index: -1 })).toBe(s);
  });

  test("what happens in one tab does not touch the others", () => {
    const s = app("a", "b");
    const n = run(s, { type: "send", tabId: "a", text: "hi" });
    expect(n.tabs[0]!.busy).toBe(true);
    expect(n.tabs[1]).toBe(s.tabs[1]!);
  });
});

describe("messages", () => {
  test("the queue goes out in order", () => {
    const s = run(app(), { type: "queue", tabId: "a", item: { text: "1" } }, { type: "queue", tabId: "a", item: { text: "2" } }, { type: "dequeue", tabId: "a" });
    expect(s.tabs[0]!.queue.map((q) => q.text)).toEqual(["2"]);
  });

  test("notes for the model go with the next message, but an aside leaves them", () => {
    const s = run(app(), { type: "shell", tabId: "a", command: "ls", output: "x.ts", exitCode: 0 });
    expect(s.tabs[0]!.pendingContext[0]).toContain("x.ts");
    expect(run(s, { type: "send", tabId: "a", text: "q", aside: true }).tabs[0]!.pendingContext).toHaveLength(1);
    expect(run(s, { type: "send", tabId: "a", text: "q" }).tabs[0]!.pendingContext).toEqual([]);
  });

  test("a long command output reaches the model by its end", () => {
    const s = run(app(), { type: "shell", tabId: "a", command: "x", output: `START${"y".repeat(9000)}END`, exitCode: 1 });
    expect(s.tabs[0]!.pendingContext[0]).toContain("END");
    expect(s.tabs[0]!.pendingContext[0]).not.toContain("START");
  });

  test("asides leave with their answers, and only they", () => {
    const text = (key: string): SessionEvent => ({ type: "text-delta", key, text: key }) as SessionEvent;
    const s = run(app(), { type: "send", tabId: "a", text: "work" }, ev(text("answer")), { type: "send", tabId: "a", text: "side", aside: true }, ev(text("side answer")));
    const drop: Action = { type: "drop-asides", tabId: "a", keepSession: true, resetContext: false };
    const n = run(s, drop);
    expect(texts(n.tabs[0]!)).toEqual(["work", "answer", "side questions removed from context"]);
    expect(run(n, drop).tabs[0]).toBe(n.tabs[0]!); // nothing left to drop
  });

  test("streamed text joins its own block, even with another one after it", () => {
    const d = (key: string, text: string) => ({ type: "text-delta", key, text }) as SessionEvent;
    expect(texts(after({ type: "text-start", key: "k1" } as SessionEvent, d("k1", "a"), d("k2", "x"), d("k1", "b")))).toEqual(["ab", "x"]);
  });

  test("text already streamed is not repeated by the final message", () => {
    const final = (streamed: boolean) => ({ type: "assistant", streamed, content: [{ type: "text", text: "hello" }] }) as unknown as SessionEvent;
    expect(texts(after(final(true)))).toEqual([]);
    expect(texts(after(final(false)))).toEqual(["hello"]);
  });
});

describe("conversations", () => {
  const used = () => {
    const s = run(
      app(),
      ev(init("claude-x")),
      ev(call("t1", "TaskCreate", { subject: "do it" })),
      ev({ type: "usage", usage: { input_tokens: 10, output_tokens: 5, cache_read_input_tokens: 100, cache_creation_input_tokens: 1 } } as SessionEvent),
      ev({ type: "context", tokens: 999 } as SessionEvent),
      { type: "add-cost", tabId: "a", usd: 0.25 },
      { type: "add-cost", tabId: "a", usd: 0.25 },
      { type: "add-context", tabId: "a", text: "note" },
      { type: "queue", tabId: "a", item: { text: "later" } },
      { type: "set-context-files", tabId: "a", files: ["CLAUDE.md", "x.ts"] },
    );
    return s;
  };

  test("usage and cost add up", () => {
    const t = used().tabs[0]!;
    expect([t.tokensIn, t.tokensOut, t.cacheRead, t.costUsd]).toEqual([111, 5, 100, 0.5]);
  });

  test("a new one starts with nothing of the last, cost included", () => {
    const t = run(used(), { type: "new-conversation", tabId: "a" }).tabs[0]!;
    expect(t).toMatchObject({ blocks: [], queue: [], tasks: [], pendingContext: [], tokensIn: 0, tokensOut: 0, cacheRead: 0, contextUsed: 0, busy: false, contextFiles: ["CLAUDE.md"] });
    expect(t.sessionId).toBeUndefined();
    expect(t.costUsd ?? 0).toBe(0);
  });

  test("a saved one opens with its messages and its own numbers", () => {
    const messages = [{ role: "user", text: "q" }, { role: "assistant", text: "r" }] as never;
    const t = run(used(), { type: "open-conversation", tabId: "a", sessionId: "old", messages, usage: { tokensIn: 7, contextUsed: 3 } as never }).tabs[0]!;
    expect(t).toMatchObject({ sessionId: "old", tokensIn: 7, contextUsed: 3 });
    expect(t.blocks.map((b) => b.kind)).toEqual(["user", "text"]);
    expect(t.costUsd ?? 0).toBe(0);
  });

  test("rolling leaves only the notice, and the brief for the next session", () => {
    const t = run(used(), { type: "roll-session", tabId: "a", brief: "so far", notice: "rolled" }).tabs[0]!;
    expect(texts(t)).toEqual(["rolled"]);
    expect(t).toMatchObject({ foldedBrief: "so far", foldedAt: t.blocks[0]!.id, contextUsed: 0 });
    expect(t.sessionId).toBeUndefined();
  });
});

describe("tools", () => {
  test("starts once, gets its input, then its result", () => {
    const t = after({ type: "tool-start", id: "t1", name: "Bash" } as SessionEvent, { type: "tool-start", id: "t1", name: "Bash" } as SessionEvent, call("t1", "Bash", { command: "ls" }), result("t1", "ok!"));
    expect(t.blocks).toHaveLength(1);
    expect(tool(t)).toMatchObject({ status: "ok", input: { command: "ls" }, result: "ok!" });
    expect(tool(after(call("t1", "Bash"), result("t1", "no", true))).status).toBe("error");
  });

  test("a denied one stays denied when its error comes back", () => {
    const s = run(app(), ev(call("t1", "Bash")), ev(ask("t1")), { type: "permission-done", tabId: "a", allowed: false }, ev(result("t1", "denied", true)));
    expect(tool(s.tabs[0]!).status).toBe("denied");
    expect(s.tabs[0]!.permission).toBeUndefined();
  });

  test("'always' is remembered only when chosen", () => {
    const s = run(app(), ev(call("t1", "Bash")), ev(ask("t1")));
    expect(run(s, { type: "permission-done", tabId: "a", allowed: true }).tabs[0]!.alwaysAllow).toEqual([]);
    const n = run(s, { type: "permission-done", tabId: "a", allowed: true, always: "Bash" });
    expect(n.tabs[0]!.alwaysAllow).toEqual(["Bash"]);
    expect(run(n, { type: "permission-done", tabId: "a", allowed: true, always: "Edit" })).toEqual(n); // nothing was asked
  });

  test("keeps the file before and after an edit, to undo it", () => {
    const snapshots = { t1: { path: "/work/a/x", before: "old" } };
    const s = run(app(), ev(call("t1", "Edit"), { snapshots }), ev(result("t1"), { after: { t1: "new" } }));
    expect(tool(s.tabs[0]!).snapshot).toEqual({ path: "/work/a/x", before: "old", after: "new" });
    expect(tool(run(s, { type: "undone", tabId: "a", toolIds: ["t1"] }).tabs[0]!).undone).toBe(true);
  });

  test("files touched are listed once, relative to the folder when inside it", () => {
    const t = after(call("1", "Read", { file_path: "/work/a/src/x.ts" }), call("2", "Edit", { file_path: "src/x.ts" }), call("3", "Read", { file_path: "/etc/hosts" }));
    expect(t.contextFiles).toEqual(["src/x.ts", "/etc/hosts"]);
  });

  test("tasks get the number of their result, change and are deleted by it", () => {
    const made = [call("1", "TaskCreate", { subject: "one" }), call("2", "TaskCreate", { subject: "two" }), result("2", "Task #2 created"), result("1", "Task #1 created")];
    expect(after(...made, call("3", "TaskUpdate", { taskId: "1", status: "completed" })).tasks).toEqual([
      { id: "1", content: "one", status: "completed" },
      { id: "2", content: "two", status: "pending" },
    ]);
    expect(after(...made, call("3", "TaskUpdate", { taskId: 2, status: "deleted" })).tasks.map((t) => t.content)).toEqual(["one"]);
  });
});

describe("the end of a turn", () => {
  const busy = () => run(app(), { type: "send", tabId: "a", text: "go" }, ev(call("t1", "Bash")), ev(ask("t1")));

  test("frees the tab and leaves nothing running", () => {
    const t = run(busy(), ev(done({ contextWindow: 1000 }))).tabs[0]!;
    expect(t).toMatchObject({ busy: false, thinking: false, sessionId: "s1", contextWindow: 1000 });
    expect(t.permission).toBeUndefined();
    expect(tool(t).status).toBe("error");
  });

  test("an error is shown", () => {
    expect(texts(run(busy(), ev(done({ isError: true, text: "limit" }))).tabs[0]!)).toContain("limit");
  });

  test("a process that dies in the middle frees the tab too; one that was idle says nothing", () => {
    const t = run(busy(), ev({ type: "exit", error: "crashed" } as SessionEvent)).tabs[0]!;
    expect(t.busy).toBe(false);
    expect(t.permission).toBeUndefined();
    expect(texts(t)).toContain("crashed");
    const idle = app();
    expect(run(idle, ev({ type: "exit" } as SessionEvent)).tabs[0]).toBe(idle.tabs[0]!);
  });
});

describe("models", () => {
  test("each answer is signed by who gave it", () => {
    const who = (model: string) => (after(init(model), { type: "text-start", key: "k" } as SessionEvent).blocks[0] as { agent?: string }).agent;
    expect([who("claude-opus"), who("deepseek-v4-flash"), who("deepseek/deepseek-v4-flash")]).toEqual([undefined, "deepseek", "deepseek"]);
  });

  test("switching forgets what the old session reported", () => {
    const t = run(app(), ev(init("claude-x")), { type: "set-model", tabId: "a", model: "deepseek" }).tabs[0]!;
    expect(t.modelOverride).toBe("deepseek");
    expect(t.model).toBeUndefined();
  });

  test("a tab without a known model runs on the default", () => {
    for (const model of [undefined, "copilot"]) expect(tabModel(newTab("/x", model), {})).toBe(ORCHESTRATOR);
  });
});
