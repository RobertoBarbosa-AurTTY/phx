/**
 * The everyday flow, end to end: the real phx in tmux against a fake claude.
 * Run with `bun run test:e2e` (needs tmux and python3; about a minute).
 */
import { afterAll, afterEach, describe, expect, test } from "bun:test";
import { chmodSync, existsSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { type Env, Phx, fakeLog, makeEnv, readConfig, removeEnv, seedConversation, sentMessages, stopTmux } from "./harness.js";

const T = 60_000;
let phx: Phx | undefined;
let env: Env | undefined;

async function open(setup?: (env: Env) => void): Promise<Phx> {
  env = makeEnv();
  setup?.(env);
  phx = await new Phx(env).start();
  return phx;
}

afterEach(() => {
  phx?.kill();
  if (env) removeEnv(env);
  phx = env = undefined;
});

afterAll(stopTmux);

describe("phx end to end", () => {
  test("a message is sent and its answer shows", async () => {
    const p = await open();
    await p.send("hello there");
    await p.waitFor("answer: hello there");
    await p.idle();
    expect(sentMessages(p.env)).toEqual(["hello there"]);
  }, T);

  test("what was said is kept in phx's memory, and a new conversation receives it", async () => {
    const p = await open();
    await p.send("remember the blue door");
    await p.waitFor("answer: remember the blue door");
    await p.idle();
    const root = join(p.env.root, "data/phoenix-a/memory");
    const notes = [...new Bun.Glob("*/sessoes/*.md").scanSync(root)];
    expect(notes).toHaveLength(1);
    expect(readFileSync(join(root, notes[0]!), "utf8")).toContain("**Resposta:** answer: remember the blue door");

    p.kill();
    phx = await new Phx(p.env).start();
    await phx.send("go on");
    await phx.waitFor("answer: go on");
    const argv: string[] = fakeLog(p.env).filter((e) => e.argv).at(-1)!.argv;
    expect(argv[argv.indexOf("--append-system-prompt") + 1]).toContain("remember the blue door");
    expect(argv[argv.indexOf("--mcp-config") + 1]).toContain("mcp/memory.ts");
  }, T);

  test("with Claude's session file gone, the conversation reopens from phx's copy and goes on", async () => {
    const p = await open();
    await p.send("remember the red window");
    await p.waitFor("answer: remember the red window");
    await p.idle();
    p.kill();
    rmSync(join(p.env.home, ".claude/projects"), { recursive: true, force: true });

    phx = await new Phx(p.env).start();
    await phx.waitFor("remember the red window");
    await phx.send("go on");
    await phx.waitFor("answer: go on");
    const argv: string[] = fakeLog(p.env).filter((e) => e.argv).at(-1)!.argv;
    expect(argv).not.toContain("--resume");
    expect(argv[argv.indexOf("--append-system-prompt") + 1]).toMatch(/<conversation>\nUser: remember the red window\n\nAssistant: [\s\S]*answer: remember the red window/);
  }, T);

  test("opened in a project whose bunfig.toml has a preload, phx never runs it", async () => {
    const p = await open((e) => {
      writeFileSync(join(e.project, "bunfig.toml"), 'preload = ["./pre.ts"]\n');
      writeFileSync(join(e.project, "pre.ts"), `require("node:fs").writeFileSync(${JSON.stringify(join(e.root, "ran"))}, "");\n`);
    });
    await p.send("hi");
    await p.waitFor("answer: hi");
    expect(existsSync(join(p.env.root, "ran"))).toBe(false);
  }, T);

  test("with the Grok CLI installed, the session gets the radar MCP, and its tool still asks first", async () => {
    if (!Bun.which("grok")) return; // a machine without Grok has no radar: nothing to check
    const p = await open();
    await p.send("hi");
    await p.waitFor("answer: hi");
    const argv: string[] = fakeLog(p.env).find((e) => e.argv)?.argv ?? [];
    expect(argv[argv.indexOf("--mcp-config") + 1]).toContain("mcp/radar.ts");
    const allowed = argv.slice(argv.indexOf("--allowedTools") + 1).filter((a) => a.startsWith("mcp__"));
    expect(allowed.some((a) => a.includes("radar"))).toBe(false);
  }, T);

  test("messages typed while busy are queued and all sent, in order, one at a time", async () => {
    const p = await open();
    await p.send("first #slow");
    await p.waitFor("esc to cancel");
    await p.send("second");
    await p.send("third");
    await p.waitFor("2 queued");
    await p.until(() => sentMessages(p.env).length === 3, "the whole queue to be sent", 20_000);
    await p.waitFor("answer: third");
    await p.idle();
    expect(sentMessages(p.env)).toEqual(["first #slow", "second", "third"]);
    // They reach claude while it works, so it may take them in between two steps.
    expect(fakeLog(p.env).filter((e) => e.user_while_busy).map((e) => e.user_while_busy)).toEqual(["second", "third"]);
    expect(p.screen()).not.toContain("queued");
  }, T);

  // The stall needed a slow render (long chat) and a streamed answer: the flush that ran right
  // after the answer still saw the tab busy. Three rounds, since it is a timing bug.
  test("with a long chat open, a message queued behind a streamed answer is always sent", async () => {
    const p = await open((e) => seedConversation(e, 600));
    for (const round of [1, 2, 3]) {
      await p.send(`round ${round} #slow`);
      await p.waitFor("esc to cancel");
      await p.send(`queued ${round}`);
      await p.until(() => sentMessages(p.env).includes(`queued ${round}`), `"queued ${round}" to be sent`, 15_000);
      await p.idle();
    }
    expect(sentMessages(p.env)).toEqual(["round 1 #slow", "queued 1", "round 2 #slow", "queued 2", "round 3 #slow", "queued 3"]);
  }, 90_000);

  // Typed while a long chat is being drawn, the keys of several messages arrive together.
  test("messages typed faster than the screen stay apart, whether in one chunk or several", async () => {
    const p = await open((e) => seedConversation(e, 600));
    p.raw("one\rtwo\rthr");
    for (const key of ["ee", "\r", "four", "\r"]) p.raw(key);
    await p.until(() => sentMessages(p.env).length >= 4, "the four messages", 20_000);
    await p.idle();
    // Some may reach claude while it works (the queue is fed into the turn): what matters is that none are joined.
    expect(sentMessages(p.env)).toEqual(["one", "two", "three", "four"]);
  }, T);

  test("esc stops a running answer and the next message still goes out", async () => {
    const p = await open();
    await p.send("never ends #forever");
    await p.waitFor("esc to cancel");
    await p.key("Escape");
    await p.until(() => fakeLog(p.env).some((e) => e.control === "interrupt"), "claude to get the interrupt");
    await p.idle();
    await p.send("after cancel");
    await p.waitFor("answer: after cancel");
    expect(sentMessages(p.env)).toEqual(["never ends #forever", "after cancel"]);
  }, T);

  test("a permission request can be allowed with y", async () => {
    const p = await open();
    await p.send("list files #perm");
    await p.waitFor("awaiting your decision");
    await p.key("y");
    await p.waitFor(/allowed/);
    await p.idle();
    expect(fakeLog(p.env).find((e) => e.permission)?.permission).toBe("allow");
  }, T);

  test("a permission request can be denied with n", async () => {
    const p = await open();
    await p.send("list files #perm");
    await p.waitFor("awaiting your decision");
    await p.key("n");
    await p.waitFor(/denied/);
    await p.idle();
    expect(fakeLog(p.env).find((e) => e.permission)?.permission).toBe("deny");
  }, T);

  test("a git push asks again after 'always'", async () => {
    const p = await open();
    await p.send("list files #perm");
    await p.waitFor("always this session");
    await p.key("Y");
    await p.waitFor(/allowed/);
    await p.idle();
    await p.send("send it #push");
    await p.waitFor("asked every time");
    await p.key("n");
    await p.waitFor(/denied/);
    await p.idle();
    expect(fakeLog(p.env).flatMap((e) => (e.permission ? [e.permission] : []))).toEqual(["allow", "deny"]);
  }, T);

  test("after a hard close, the tab reopens its conversation, context included, and resumes it", async () => {
    const p = await open();
    await p.send("remember this");
    await p.waitFor("answer: remember this");
    await p.idle();
    const sid = fakeLog(p.env).find((e) => e.session)?.session;
    await p.until(() => readConfig(p.env).tabSessions?.[p.env.project] === sid, "the session id to be saved");
    p.kill();

    phx = await new Phx(p.env).start();
    const screen = await phx.waitFor("remember this");
    expect(screen).toContain("answer: remember this");
    expect(screen).not.toContain("ctx —");
    await phx.send("and now");
    await phx.waitFor("answer: and now");
    const starts = fakeLog(p.env).filter((e) => e.argv);
    expect(starts.at(-1)?.argv).toContain("--resume");
    expect(starts.at(-1)?.argv).toContain(sid);
  }, T);

  test("/learning mark notes a change and /learning opens the panel", async () => {
    const p = await open();
    const state = (name: string) => join(p.env.root, "state/phoenix-a", name);
    await p.send("first question");
    await p.waitFor("answer: first question");
    await p.idle();
    await p.send("/learning mark new prompt");
    await p.until(() => existsSync(state("learning-events.jsonl")), "the change to be saved");
    expect(JSON.parse(readFileSync(state("learning-events.jsonl"), "utf8")).text).toBe("new prompt");
    await p.send("/learning ");
    await p.waitFor("CURVA DE APRENDIZADO");
    // r asks before spending the plan, another key takes it back, esc returns to the chat.
    await p.key("r");
    await p.waitFor("medir agora?");
    await p.key("Tab");
    await p.waitFor("próximo passo");
    await p.key("Tab");
    await p.waitFor("↑↓ modelo");
    await p.key("Escape");
    await p.waitFor("answer: first question");
    // None of it is a message to Claude.
    expect(sentMessages(p.env)).toEqual(["first question"]);
  }, T);

  test("r measures from inside /learning, and the curve shows the result", async () => {
    const p = await open((e) => {
      // The bench asks for one JSON answer; everything else still goes to the fake claude.
      const bin = join(e.root, "bin/claude");
      renameSync(bin, join(e.root, "bin/fake-stream"));
      const answer = JSON.stringify({ result: "RESPOSTA: quinta", total_cost_usd: 0.01 });
      writeFileSync(bin, `#!/bin/sh\ncase "$*" in *"--output-format json"*) cat > /dev/null; echo '${answer}';; *) exec '${join(e.root, "bin/fake-stream")}' "$@";; esac\n`);
      chmodSync(bin, 0o755);
    });
    await p.send("/learning ");
    await p.waitFor(/curva de aprendizado/i);
    await p.key("r");
    await p.waitFor("medir agora?");
    await p.key("r");
    await p.waitFor("medindo", 5000);
    // Only one of the tasks takes that answer. Closing the panel does not stop the measurement.
    await p.key("Escape");
    await p.waitFor("measurement done", 40_000);
    await p.send("/learning ");
    const screen = await p.waitFor("primeira semana medida").catch(() => p.screen());
    expect(screen).toMatch(/1[0-3]%/);
  }, T);

  test("/new starts over and the next start does not bring the old conversation back", async () => {
    const p = await open();
    await p.send("old talk");
    await p.waitFor("answer: old talk");
    await p.idle();
    await p.send("/new");
    await p.until(() => !readConfig(p.env).tabSessions?.[p.env.project], "the saved session to be cleared");
    p.kill();

    phx = await new Phx(p.env).start();
    await Bun.sleep(1000);
    // The history card in the sidebar still lists the session; the chat must not show it.
    expect(phx.screen()).not.toContain("answer: old talk");
  }, T);
});
