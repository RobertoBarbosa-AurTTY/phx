import { expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { bunMcp } from "./bunMcp.js";

test("a server starts in a project without running its bunfig preload or reading its .env", () => {
  const project = mkdtempSync(join(tmpdir(), "phx-mcp-"));
  try {
    writeFileSync(join(project, "bunfig.toml"), 'preload = ["./pre.ts"]\n');
    writeFileSync(join(project, "pre.ts"), 'console.log("PRELOAD");\n');
    writeFileSync(join(project, ".env"), "PHX_LEAK=leaked\n");
    const probe = join(project, "probe.ts");
    writeFileSync(probe, 'console.log(process.env.PHX_LEAK ?? "clean");\n');
    // The project is hostile: plain `bun run` does run its code.
    expect(spawnSync(process.execPath, ["run", probe], { cwd: project, encoding: "utf8" }).stdout).toBe("PRELOAD\nleaked\n");
    const { command, args } = bunMcp(probe);
    expect(spawnSync(command, args, { cwd: project, encoding: "utf8" }).stdout).toBe("clean\n");
  } finally {
    rmSync(project, { recursive: true, force: true });
  }
});

test("the session starts no MCP with a bare `bun run`", () => {
  const session = readFileSync(new URL("../claude/session.ts", import.meta.url), "utf8");
  expect(session).not.toMatch(/command: process\.execPath/);
});
