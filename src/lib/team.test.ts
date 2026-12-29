import { expect, test } from "bun:test";
import { chmodSync, mkdtempSync, readFileSync, existsSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { ClaudeSession } from "../claude/session.js";
import { MAX_TEAM, TEAM_AGENTS } from "./team.js";

/** Starts a session on a fake `claude` that only writes down how it was called. */
async function launched(options: { team?: boolean; chatMode?: boolean }) {
  const dir = mkdtempSync(join(tmpdir(), "phx-team-"));
  const out = join(dir, "out.json");
  writeFileSync(join(dir, "claude"), `#!${process.execPath}\nrequire("node:fs").writeFileSync(${JSON.stringify(out)}, JSON.stringify({ args: process.argv.slice(2), max: process.env.CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS ?? null }));\n`);
  chmodSync(join(dir, "claude"), 0o755);
  const env = { ...process.env, PATH: `${dir}:${process.env.PATH}` };
  delete (env as NodeJS.ProcessEnv).CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS;
  const session = new ClaudeSession({ cwd: dir, env, ...options });
  session.send("hi");
  for (let i = 0; i < 100 && !existsSync(out); i++) await Bun.sleep(50);
  session.stop();
  return JSON.parse(readFileSync(out, "utf8")) as { args: string[]; max: string | null };
}

test("the team goes to claude with its roles and its limit", async () => {
  const { args, max } = await launched({ team: true });
  expect(JSON.parse(args[args.indexOf("--agents") + 1]!)).toEqual(TEAM_AGENTS);
  expect(max).toBe(String(MAX_TEAM));
});

test("without the team, or in chat mode, nothing is added", async () => {
  for (const options of [{}, { team: true, chatMode: true }]) {
    const { args, max } = await launched(options);
    expect(args).not.toContain("--agents");
    expect(max).toBeNull();
  }
});
