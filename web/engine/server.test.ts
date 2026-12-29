/**
 * phx-web without the browser: the real engine (its own process, with phx's controller and hooks) against the
 * fake claude of e2e/, called through Next's own route handlers. HOME, config, state and tickets are in a temp folder.
 */
import { afterAll, afterEach, beforeAll, describe, expect, mock, test } from "bun:test";
import { cpSync, existsSync, mkdirSync, readFileSync, statSync, symlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { type Env, fakeLog, makeEnv, readConfig, removeEnv, seedConversation, sentMessages, writeConfig } from "../../e2e/harness";
import { type Ask, type EngineState, type Patch, applyPatch } from "../src/lib/engine";

const T = 30_000;
const HERE = "http://127.0.0.1:3000";
const root = join(import.meta.dir, "../..");
const OLD = "00000000-0000-4000-8000-000000000001";

let env: Env;
let socket: string;
let proc: ReturnType<typeof Bun.spawn>;
type Handler = (r: Request) => Promise<Response>;
let api: { ask: Handler; events: Handler; files: Handler };

/** A page: it keeps the state the patches add up to, like the browser does. */
class Page {
  state?: EngineState;
  patches: Patch[] = [];
  private stop = new AbortController();
  async open() {
    const res = await api.events(new Request(`${HERE}/api/phx/events?client=p1`, { headers: { host: "127.0.0.1:3000" }, signal: this.stop.signal }));
    void this.listen(res.body!).catch(() => {});
    await this.until((s) => !!s.tab, "the first patch");
    return this;
  }
  private async listen(body: ReadableStream<Uint8Array>) {
    const decoder = new TextDecoder();
    let buf = "";
    for await (const chunk of body as unknown as AsyncIterable<Uint8Array>) {
      buf += decoder.decode(chunk, { stream: true });
      for (let end = buf.indexOf("\n\n"); end >= 0; end = buf.indexOf("\n\n")) {
        const data = buf.slice(0, end);
        buf = buf.slice(end + 2);
        if (!data.startsWith("data: ")) continue;
        const patch = JSON.parse(data.slice(6)) as Patch;
        this.patches.push(patch);
        this.state = applyPatch(this.state, patch);
      }
    }
  }
  get tab() {
    return this.state!.tab;
  }
  get texts() {
    return this.state!.blocks.flatMap((b) => ("text" in b ? [b.text] : []));
  }
  async until(check: (s: EngineState) => boolean, what: string, timeout = 10_000) {
    for (const end = Date.now() + timeout; Date.now() < end; await Bun.sleep(20)) if (this.state && check(this.state)) return;
    throw new Error(`the page never showed ${what}: ${JSON.stringify({ tab: this.state?.tab, blocks: this.state?.blocks.slice(-4) })}`);
  }
  says(text: string) {
    return this.until((s) => s.blocks.some((b) => "text" in b && b.text.includes(text)), `"${text}"`);
  }
  idle() {
    return this.until((s) => !s.tab.busy && !s.tab.queue.length, "the end of the turn", 15_000);
  }
  async ask(a: Ask): Promise<{ status: number; error?: string }> {
    const res = await api.ask(new Request(`${HERE}/api/phx/ask`, { method: "POST", headers: { host: "127.0.0.1:3000", origin: HERE }, body: JSON.stringify(a) }));
    return { status: res.status, ...((await res.json()) as { error?: string }) };
  }
  async send(text: string) {
    expect(await this.ask({ do: "submit", tab: this.tab.id, text })).toMatchObject({ status: 200 });
  }
  close() {
    this.stop.abort();
  }
}

function startEngine() {
  const { DEEPSEEK_API_KEY, SANDBASE_API_KEY, SANDBASE_API_KEY_B, ...rest } = process.env;
  proc = Bun.spawn([process.execPath, "--no-env-file", `--config=${join(root, "mcp/bunfig.toml")}`, "run", join(import.meta.dir, "server.ts"), socket], {
    env: {
      ...rest, HOME: env.home, XDG_CONFIG_HOME: env.config, XDG_STATE_HOME: join(env.root, "state"), XDG_CACHE_HOME: join(env.root, "cache"), XDG_DATA_HOME: join(env.root, "data"),
      CTUI_TICKETS: join(env.root, "tickets"), CTUI_STUDY: join(env.root, "study"), FAKE_LOG: env.log, PATH: `${join(env.root, "bin")}:${process.env.PATH}`, PHX_DIR: root, PHX_CWD: env.project,
    },
    stdin: "ignore", stdout: Bun.file(join(env.root, "engine.log")), stderr: Bun.file(join(env.root, "engine.err")),
  });
  return ready();
}
async function ready() {
  for (const end = Date.now() + 15_000; Date.now() < end; await Bun.sleep(50)) {
    if (await fetch("http://phx/health", { unix: socket } as RequestInit).then((r) => r.ok, () => false)) return;
    if (proc.exitCode !== null) break;
  }
  throw new Error(`the engine did not start: ${readFileSync(join(env.root, "engine.err"), "utf8")}`);
}

let page: Page;
beforeAll(async () => {
  env = makeEnv("/var/tmp");
  seedConversation(env, 2);
  writeConfig(env, { effort: "medium", details: true, mine: "kept" });
  writeFileSync(join(env.project, "notes.md"), "x");
  writeFileSync(join(env.config, "phoenix-a/web.json"), JSON.stringify({ tabs: [env.project] }));
  socket = join(env.root, "phx.sock");
  process.env.PHX_WEB_SOCKET = socket;
  mock.module("server-only", () => ({}));
  await startEngine();
  const route = async (name: string) => (await import(`../src/app/api/phx/${name}/route.ts`)) as Record<string, Handler>;
  api = { ask: (await route("ask")).POST!, events: (await route("events")).GET!, files: (await route("files")).GET! };
  page = await new Page().open();
}, T);
afterAll(async () => {
  page?.close();
  proc?.kill();
  await proc?.exited;
  delete process.env.PHX_WEB_SOCKET;
  if (env) removeEnv(env);
});
// Each case starts in an empty conversation.
afterEach(async () => {
  await page.ask({ do: "close" });
  if (page.tab.busy) await page.ask({ do: "interrupt", tab: page.tab.id });
  await page.idle();
  await page.send("/new");
  await page.until((s) => !s.blocks.length, "an empty chat");
}, T);

describe("who may call", () => {
  const status = async (headers: Record<string, string>) => (await api.ask(new Request(`${HERE}/api/phx/ask`, { method: "POST", headers, body: "{}" }))).status;
  test("another site, another host or none is refused before reaching the engine", async () => {
    expect(await status({ host: "127.0.0.1:3000", origin: "https://evil.example" })).toBe(403);
    expect(await status({ host: "evil.example:3000", origin: "http://evil.example:3000" })).toBe(403); // a domain pointed at 127.0.0.1
    expect(await status({ host: "localhost.evil.example" })).toBe(403);
    expect(await status({ host: "127.0.0.1:3000", "sec-fetch-site": "cross-site" })).toBe(403);
    expect(await status({})).toBe(403);
  });

  test("every method of every route asks", () => {
    const missing: string[] = [];
    for (const file of new Bun.Glob("**/route.ts").scanSync(join(import.meta.dir, "../src/app/api"))) {
      const code = readFileSync(join(import.meta.dir, "../src/app/api", file), "utf8");
      for (const body of code.split(/^export (?=(?:async )?(?:function|const) (?:GET|POST|PUT|PATCH|DELETE)\b)/m).slice(1)) if (!/\brefuse\(/.test(body)) missing.push(`${file}: ${body.slice(0, 40)}`);
    }
    expect(missing).toEqual([]);
  });

  test("only this user can open the engine's socket", () => {
    expect(statSync(socket).mode & 0o777).toBe(0o600);
  });
});

describe("a conversation", () => {
  test("the answer streams in, each patch with only the new text", async () => {
    const from = page.patches.length;
    await page.send("hello #slow");
    await page.says("answer: hello");
    await page.idle();
    expect(sentMessages(env)).toEqual(["hello #slow"]);
    const patches = page.patches.slice(from);
    expect(patches.some((p) => p.blocks?.add.length)).toBe(true);
    expect(page.tab.sessionId).toBeTruthy();
    // A page opened now gets the same chat, whole.
    const other = await new Page().open();
    expect(other.state!.blocks).toEqual(page.state!.blocks);
    other.close();
  }, T);

  test("messages sent while busy wait their turn, and one can be taken out", async () => {
    await page.send("one #slow");
    await page.until((s) => s.tab.busy, "busy");
    for (const m of ["two", "three", "four"]) await page.send(m);
    await page.until((s) => s.tab.queue.length === 3, "the queue");
    await page.ask({ do: "unqueue", tab: page.tab.id, index: 1 });
    await page.says("answer: four");
    await page.idle();
    expect(sentMessages(env).slice(-3)).toEqual(["one #slow", "two", "four"]);
    // Claude has them already; the one removed was taken back before it was read.
    expect(fakeLog(env).filter((e) => e.user_while_busy).map((e) => e.user_while_busy)).toEqual(["two", "three", "four"]);
    expect(fakeLog(env).filter((e) => "cancel" in e).at(-1)).toEqual({ cancel: true });
  }, T);

  test("a message sent while it works is taken in by the same answer", async () => {
    await page.send("work #steps");
    await page.until((s) => s.tab.busy, "busy");
    await page.send("and this too");
    await page.says("answer: work #steps");
    await page.idle();
    expect(fakeLog(env).filter((e) => e.taken_in).at(-1)).toEqual({ taken_in: "and this too" });
    expect(page.texts.filter((t) => t === "and this too")).toHaveLength(1);
    expect(page.tab.queue).toEqual([]);
  }, T);

  test("one stop is enough: what was waiting stays until you let it go", async () => {
    await page.send("go #forever");
    await page.until((s) => s.blocks.some((b) => b.kind === "text" && b.text.includes("word5")), "the stream");
    await page.send("held one");
    await page.until((s) => s.tab.queue.length === 1, "the queue");
    await page.ask({ do: "interrupt", tab: page.tab.id });
    await page.until((s) => !s.tab.busy && s.tab.held, "the stop");
    await Bun.sleep(300);
    expect([page.tab.busy, page.tab.queue.length, sentMessages(env).includes("held one")]).toEqual([false, 1, false]);
    await page.ask({ do: "resume", tab: page.tab.id });
    await page.says("answer: held one");
    await page.idle();
  }, T);

  test("an edited prompt takes the place of the old one, from the answer before it", async () => {
    await page.ask({ do: "action", id: "conv:0" });
    await page.until((s) => !s.blocks.length, "a new conversation");
    await page.send("before it");
    await page.says("answer: before it");
    await page.idle();
    await page.send("typo here");
    await page.says("answer: typo here");
    await page.idle();
    const old = page.state!.blocks.findLast((b) => b.kind === "user" && b.text === "typo here")!;
    expect(await page.ask({ do: "submit", tab: page.tab.id, text: "fixed here", editOf: old.id })).toMatchObject({ status: 200 });
    await page.says("answer: fixed here");
    await page.idle();
    expect(page.texts).toContain("before it");
    expect(page.texts).not.toContain("typo here");
    const argv = fakeLog(env).flatMap((e) => ("argv" in e ? [e.argv as string[]] : [])).at(-1)!;
    expect(argv).toContain("--resume-session-at");
    expect(argv).toContain("--fork-session");
  }, T);

  test("stopping frees the tab, and the next message is answered", async () => {
    await page.send("go #forever");
    await page.until((s) => s.blocks.some((b) => b.kind === "text" && b.text.includes("word5")), "the stream");
    await page.ask({ do: "interrupt", tab: page.tab.id });
    await page.idle();
    await page.send("after");
    await page.says("answer: after");
  }, T);

  test("secrets are masked on the way out, and the page says so", async () => {
    await page.send("my key: DB_PASSWORD=Zx9Kq2Lm8Rt4");
    await page.says("masked before sending");
    await page.idle();
    expect(sentMessages(env).at(-1)).toBe("my key: DB_PASSWORD=‹SECRET›");
  }, T);
});

describe("agents", () => {
  test("one goes on after the answer, and a changed setting does not end it", async () => {
    const agents = () => page.state!.blocks.flatMap((b) => (b.kind === "team" ? b.agents : []));
    await page.send("split it #team");
    await page.says("answer: split it #team");
    await page.idle();
    expect(agents()).toMatchObject([
      { name: "reader", status: "ok", report: "report of reader", actions: 1 },
      { name: "tester", status: "running", log: [{ text: "Running tests" }] },
    ]);
    const processes = () => fakeLog(env).filter((e) => e.argv).length;
    const before = processes();
    await page.send("/filter"); // it restarts the idle sessions
    await page.send("/filter");
    // Changing the mode or the model would end it: both wait.
    const refusals = () => page.texts.filter((t) => t.startsWith("agents are still working")).length;
    const { mode, model } = page.tab;
    await page.ask({ do: "action", id: "mode" });
    await page.until(() => refusals() === 1, "why the mode did not change");
    await page.send("/model haiku");
    await page.until(() => refusals() === 2, "why the model did not change");
    expect(page.tab).toMatchObject({ mode, model });
    await page.send("and now #endteam");
    await page.until(() => agents().every((a) => a.status === "ok"), "the end of the second agent");
    await page.idle();
    expect(processes()).toBe(before);
  }, T);

  test("stop ends the agents at once, even after the answer, and the conversation goes on", async () => {
    const running = () => page.state!.blocks.flatMap((b) => (b.kind === "team" ? b.agents.filter((a) => a.status === "running") : []));
    await page.send("split again #team");
    await page.says("answer: split again #team");
    await page.until((s) => !s.tab.busy && running().length === 1, "an agent left working");
    const session = page.tab.sessionId;
    await page.ask({ do: "interrupt", tab: page.tab.id });
    await page.until(() => running().length === 0, "the agents to stop");
    await page.ask({ do: "resume", tab: page.tab.id });
    await page.send("after the stop");
    await page.says("answer: after the stop");
    await page.idle();
    expect(page.tab.sessionId).toBe(session);
    expect(fakeLog(env).filter((e) => e.argv).at(-1)!.argv).toContain("--resume");
  }, T);
});

describe("permissions", () => {
  const asked = async () => {
    await page.send("do it #perm");
    await page.until((s) => !!s.tab.permission, "the question");
    return page.tab.permission!;
  };
  const decisions = () => fakeLog(env).flatMap((e) => ("permission" in e ? [e.permission] : []));

  test("nothing runs until the answer, which counts once", async () => {
    const before = decisions().length;
    const p = await asked();
    expect(p).toMatchObject({ toolName: "Bash", input: { command: "ls" } });
    expect(decisions()).toHaveLength(before);
    const permit: Ask = { do: "permit", tab: page.tab.id, requestId: p.requestId, choice: "allow" };
    expect(await page.ask(permit)).toMatchObject({ status: 200 });
    await page.says("allowed");
    expect(await page.ask(permit)).toMatchObject({ status: 409, error: "This request was already answered." });
    expect(decisions().slice(before)).toEqual(["allow"]);
  }, T);

  test("denied is denied", async () => {
    const p = await asked();
    await page.ask({ do: "permit", tab: page.tab.id, requestId: p.requestId, choice: "deny" });
    await page.says("denied");
    expect(decisions().at(-1)).toBe("deny");
    expect(page.state!.blocks.find((b) => b.kind === "tool")).toMatchObject({ status: "denied" });
  }, T);

  test("'always' covers the tool, but never a dangerous command", async () => {
    const answer = async (choice: "always" | "deny") => page.ask({ do: "permit", tab: page.tab.id, requestId: page.tab.permission!.requestId, choice });
    const push = async () => {
      await page.send("now #push");
      await page.until((s) => !!s.tab.permission, "the question about git push");
      return page.tab.permission!;
    };
    expect((await push()).danger).toContain("git");
    await answer("always"); // counts once: it is not remembered
    await page.idle();
    expect((await asked()).danger).toBeUndefined();
    await answer("always");
    await page.idle();
    const before = decisions().length;
    await page.send("again #perm");
    await page.until(() => decisions().length > before, "a decision");
    await page.idle();
    expect(decisions().slice(before)).toEqual(["allow"]); // nobody was asked
    await push();
    await answer("deny");
    await page.says("denied");
    expect(decisions().at(-1)).toBe("deny");
  }, T);
});

test("/filter terms: the names saved there do not reach the model", async () => {
  await page.send("/filter terms");
  await page.until((s) => s.overlay?.kind === "file", "the list");
  await page.ask({ do: "file", what: "save", text: "acme\n" });
  await page.until((s) => !s.overlay, "the chat again");
  await page.send("the api.acme.com on 10.0.0.7 is down");
  await page.says("answer:");
  await page.idle();
  expect(sentMessages(env).at(-1)).toContain("the ‹INTERNAL› on ‹IP› is down");
}, T);

describe("requests that must do nothing", () => {
  test("for a tab no longer in front, an action not on the list, an answer to no question", async () => {
    const sent = sentMessages(env).length;
    expect((await page.ask({ do: "submit", tab: "tab999", text: "lost" })).status).toBe(409);
    expect(await page.ask({ do: "action", id: "quit" })).toMatchObject({ status: 409, error: "Unknown action." });
    expect((await page.ask({ do: "answer", text: "x" })).status).toBe(409);
    expect((await page.ask({ do: "open", id: "nope" })).status).toBe(409);
    expect((await page.ask({ do: "format-disk" } as never)).status).toBe(409);
    expect(sentMessages(env)).toHaveLength(sent);
  });

  test("a command of the terminal's screen explains itself instead of going to Claude", async () => {
    const sent = sentMessages(env).length;
    await page.send("/theme");
    await page.says("only for the terminal");
    expect(sentMessages(env)).toHaveLength(sent);
  });
});

describe("what it keeps", () => {
  test("a saved conversation opens with its messages and goes on from there", async () => {
    expect(await page.ask({ do: "open", id: OLD })).toMatchObject({ status: 200 });
    await page.says("old answer 1");
    expect(page.tab.sessionId).toBe(OLD);
    await page.send("more");
    await page.says("answer: more");
    expect(fakeLog(env).findLast((e) => e.argv)!.argv.join(" ")).toContain(`--resume ${OLD}`);
  }, T);

  test("a ticket opened on the page is a note in the folder", async () => {
    await page.ask({ do: "ticket", id: 0, to: "new" });
    await page.until((s) => s.overlay?.kind === "prompt", "the title box");
    await page.ask({ do: "answer", text: "Fix the thing" });
    await page.until((s) => s.tickets.some((t) => t.title === "Fix the thing" && t.status === "open"), "the ticket");
    expect([...new Bun.Glob("**/*.md").scanSync(join(env.root, "tickets"))].join()).toContain("Fix the thing");
  });

  test("a setting is shared with the terminal, and the rest of its file stays", async () => {
    expect(page.state!.app.effort).toBe("medium");
    await page.ask({ do: "effort", level: "high" });
    await page.until((s) => s.app.effort === "high", "the effort");
    expect(readConfig(env)).toMatchObject({ effort: "high", details: true, mine: "kept" });
  });

  test("the @ menu lists the files of the folder", async () => {
    const res = await api.files(new Request(`${HERE}/api/phx/files?q=notes`, { headers: { host: "127.0.0.1:3000" } }));
    expect(await res.json()).toContain("notes.md");
  });

  test("a new tab in a missing folder creates it only when confirmed twice", async () => {
    const dir = join(env.root, "new", "folder");
    await page.ask({ do: "action", id: "newtab" });
    await page.until((s) => s.overlay?.kind === "prompt", "the directory box");
    await page.ask({ do: "answer", text: dir });
    await page.until((s) => s.overlay?.kind === "prompt" && !!s.overlay.error?.includes("confirm again"), "the question");
    expect(existsSync(dir)).toBe(false);
    await page.ask({ do: "answer", text: dir });
    await page.until((s) => !s.overlay && s.tab.cwd === dir, "the new tab");
    expect(statSync(dir).isDirectory()).toBe(true);
    // The tests after this one go on in the first tab.
    await page.ask({ do: "action", id: "tabclose:1" });
    await page.until((s) => s.tab.cwd !== dir, "the first tab again");
  }, T);
});

test("a controller that breaks ends the engine and says why, instead of hanging", async () => {
  const phx = join(env.root, "broken");
  mkdirSync(phx);
  cpSync(join(root, "src"), join(phx, "src"), { recursive: true });
  symlinkSync(join(root, "node_modules"), join(phx, "node_modules"));
  const file = join(phx, "src/ui/app/controller.ts");
  const code = readFileSync(file, "utf8");
  const broken = code.replace(/(export function useController\([^)]*\)[^{]*\{)/, '$1 throw new Error("broken on purpose");');
  expect(broken).not.toBe(code);
  writeFileSync(file, broken);
  const p = Bun.spawn([process.execPath, "--no-env-file", "run", join(import.meta.dir, "server.ts"), join(env.root, "broken.sock")], {
    env: { PATH: process.env.PATH, HOME: env.home, XDG_CONFIG_HOME: join(env.root, "broken-config"), XDG_STATE_HOME: join(env.root, "broken-state"), PHX_DIR: phx },
    cwd: env.root, stdin: "ignore", stdout: "ignore", stderr: "pipe", timeout: 10_000,
  });
  expect(await new Response(p.stderr).text()).toContain("broken on purpose");
  expect(await p.exited).toBe(1);
}, T);

test("/restart ends the engine cleanly, and the next one brings the conversation back", async () => {
  await page.send("remember me");
  await page.says("answer: remember me");
  await page.idle();
  const file = join(env.config, "phoenix-a/web.json");
  for (let i = 0; i < 100 && !readFileSync(file, "utf8").includes(page.tab.sessionId!); i++) await Bun.sleep(50);
  await page.send("/restart");
  expect(await proc.exited).toBe(0);
  expect(existsSync(socket)).toBe(false);
  page.close();
  await startEngine();
  page = await new Page().open();
  expect(page.texts).toContain("answer: remember me");
}, T);
