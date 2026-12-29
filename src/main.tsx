#!/usr/bin/env bun
/**
 * Entry point: a small supervisor that runs the app (app.tsx) as a child process.
 *
 * ctrl+r (update and restart) makes the app exit with RESTART_CODE, and this loop starts a fresh
 * one. Bun cannot replace its own process (no exec), and starting the new app from inside the old
 * one left every previous phx alive and waiting, ~200 MB each, for as long as the terminal lived.
 * This file must stay light: it imports nothing of the app.
 */
import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import { fileURLToPath } from "node:url";
import { RESTART_CODE } from "./lib/restart.js";

const APP = fileURLToPath(new URL("./app.tsx", import.meta.url));
// phx opens in the user's project, whose bunfig.toml Bun would load, running its `preload`. The `phx` command passes the same.
const BUNFIG = fileURLToPath(new URL("../mcp/bunfig.toml", import.meta.url));
let child: ChildProcess | undefined;

// `--foco` is phx-web in focus mode; `--foco --tui` keeps the lock in the terminal instead.
const args = process.argv.slice(2);
if (args.includes("--foco") && !args.includes("--tui")) {
  const launcher = Bun.which("phx-web") ?? fileURLToPath(new URL("../scripts/phx-web", import.meta.url));
  process.exit(spawnSync(launcher, ["foco"], { stdio: "inherit" }).status ?? 1);
}

// The app owns the terminal (raw mode); signals sent to phx are passed on, not acted on here.
for (const sig of ["SIGINT", "SIGTERM", "SIGHUP"] as const) {
  process.on(sig, () => child?.kill(sig));
}

for (;;) {
  const code = await new Promise<number>((resolve) => {
    child = spawn(process.execPath, [`--config=${BUNFIG}`, "run", APP, ...process.argv.slice(2)], { stdio: "inherit" });
    child.on("error", (e) => {
      console.error(`phx: could not start (${e.message})`);
      resolve(1);
    });
    child.on("exit", (status, signal) => resolve(signal ? 1 : (status ?? 0)));
  });
  child = undefined;
  if (code !== RESTART_CODE) process.exit(code);
}
