import { afterAll, beforeAll, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// The folders are read when the modules load, so each case runs in its own process, away from the user's files.
let home: string;
beforeAll(() => void (home = mkdtempSync(join(tmpdir(), "phx-env-"))));
afterAll(() => rmSync(home, { recursive: true, force: true }));

function run(code: string): any {
  const file = join(home, "case.ts");
  writeFileSync(file, code.replaceAll("SRC", join(import.meta.dir, "..")));
  const { DEEPSEEK_API_KEY, SANDBASE_API_KEY, SANDBASE_API_KEY_B, ...rest } = process.env;
  const env = { ...rest, HOME: home, XDG_CONFIG_HOME: join(home, "config"), XDG_STATE_HOME: join(home, "state"), ANTHROPIC_API_KEY: "claude-key", CLAUDE_CODE_SUBAGENT_MODEL: "opus" };
  const p = Bun.spawnSync([process.execPath, "--no-env-file", file], { env, cwd: home });
  if (p.exitCode) throw new Error(p.stderr.toString());
  return JSON.parse(p.stdout.toString());
}

test("DeepSeek: the key is saved for the user only, and Claude's never goes with it", () => {
  const e = run(`
    import { deepseekEnv, deepseekKey, saveDeepseekKey } from "SRC/providers/deepseek.ts";
    saveDeepseekKey("  sk-test  ");
    const e = deepseekEnv("deepclaude pro", deepseekKey()!);
    console.log(JSON.stringify(e)); process.exit(0);`);
  expect(e.ANTHROPIC_AUTH_TOKEN).toBe("sk-test");
  expect(e.ANTHROPIC_API_KEY).toBeUndefined();
  expect(e.ANTHROPIC_BASE_URL).toStartWith("http://127.0.0.1:");
  for (const k of ["ANTHROPIC_MODEL", "ANTHROPIC_DEFAULT_OPUS_MODEL", "ANTHROPIC_DEFAULT_SONNET_MODEL", "ANTHROPIC_DEFAULT_HAIKU_MODEL", "CLAUDE_CODE_SUBAGENT_MODEL"]) expect(e[k]).toBe("deepseek-v4-pro");
  expect(statSync(join(home, "config/phoenix-a/deepseek.key")).mode & 0o777).toBe(0o600);
});

test("free: its own model, no key of Claude's and no subagent", () => {
  const e = run(`
    import { freeModel, isFreeModel, sandbaseEnv, sandbaseKey, saveSandbaseKey } from "SRC/providers/sandbase.ts";
    saveSandbaseKey("key-a");
    const e = sandbaseEnv("free", sandbaseKey()!);
    console.log(JSON.stringify({ ...e, other: freeModel("free:z-ai/x"), is: ["free", "free:x", "freedom", undefined].map(isFreeModel) })); process.exit(0);`);
  expect(e.ANTHROPIC_MODEL).toBe("deepseek/deepseek-v4.1-flash:free");
  expect(e.ANTHROPIC_API_KEY).toBeUndefined();
  expect(e.CLAUDE_CODE_SUBAGENT_MODEL).toBeUndefined();
  expect(e.other).toBe("z-ai/x");
  expect(e.is).toEqual([true, true, false, false]);
  expect(statSync(join(home, "config/phoenix-a/sandbase.key")).mode & 0o777).toBe(0o600);
});

test("free: the daily cap counts what the other computers used", () => {
  mkdirSync(join(home, "config/phoenix-a"), { recursive: true });
  writeFileSync(join(home, "config/phoenix-a/sandbase-b.key"), "key-b\n");
  const r = run(`
    import { noteFreeRequest, setRemoteFreeUsage, utcDay } from "SRC/lib/freeQuota.ts";
    import { activeFreeKey, sandbaseEnv } from "SRC/providers/sandbase.ts";
    noteFreeRequest();
    const first = activeFreeKey("key-a");
    setRemoteFreeUsage(utcDay(), 199);
    const second = activeFreeKey("key-a");
    setRemoteFreeUsage(utcDay(), 399);
    // At the cap the proxy answers by itself: nothing leaves this computer.
    const res = await fetch(sandbaseEnv("free", "key-a").ANTHROPIC_BASE_URL + "/v1/messages", { method: "POST", body: "{}" });
    console.log(JSON.stringify({ first, second, status: res.status, text: await res.text() })); process.exit(0);`);
  expect(r).toMatchObject({ first: "key-a", second: "key-b", status: 400 });
  expect(r.text).toContain("free daily limit reached (400/400)");
});
