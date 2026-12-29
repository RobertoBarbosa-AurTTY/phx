// ctrl+r: the UI shows an "updating" overlay while this pulls the repo (ff-only), installs what the
// lockfile asks for, checks that the new code still builds, and then exits with RESTART_CODE so the
// supervisor (main.tsx) starts a fresh app. If any of it fails, go back to the previous commit and
// its dependencies, without touching changes that were not committed.
// Imported by main.tsx, so it must stay free of app imports.
import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
/** What starts as its own process: each one must build. */
const ENTRIES = ["src/app.tsx", "src/mcp/tickets.ts", "src/mcp/radar.ts", "mcp/deepseek.ts"];

/** Exit status that asks the supervisor (main.tsx) for a fresh app. */
export const RESTART_CODE = 75;
let pending = false;
let finalMsg: string | undefined;

export const requestRestart = () => {
  pending = true;
};
export const restartRequested = () => pending;

const runAsync = (cwd: string, cmd: string, args: string[], timeout = 60_000): Promise<string> =>
  new Promise((resolve, reject) => {
    execFile(cmd, args, { cwd, encoding: "utf8", timeout }, (error, stdout) => {
      if (error) reject(error);
      else resolve(stdout.trim());
    });
  });
const errText = (e: unknown) => {
  const lines = (String((e as { stderr?: string }).stderr || "").trim() || (e as Error).message).split("\n");
  return (lines.find((l) => /^\s*(error|fatal)\b/i.test(l)) ?? lines[0]!).trim();
};

/** Installs exactly what the lockfiles say: fast, and offline, when nothing is missing. phx-web only where it is in use. */
async function install(root: string): Promise<void> {
  for (const dir of [root, join(root, "web")]) {
    if (dir !== root && !existsSync(join(dir, "node_modules"))) continue;
    await runAsync(dir, process.execPath, ["install", "--frozen-lockfile"], 5 * 60_000);
  }
}

/** Updates from git, installs and validates, reporting each step via `onStatus`; returns and stores the
 * final one-line status. Never throws. */
export async function updateFromGitAsync(onStatus: (msg: string) => void, root = ROOT, entries = ENTRIES): Promise<string> {
  try {
    const before = await runAsync(root, "git", ["rev-parse", "HEAD"]);
    onStatus("git pull...");
    await runAsync(root, "git", ["pull", "--ff-only"]);
    const same = (await runAsync(root, "git", ["rev-parse", "HEAD"])) === before;
    onStatus("installing dependencies...");
    try {
      // Also when nothing came: the repo may have been pulled by hand.
      await install(root);
    } catch (e) {
      if (same) return (finalMsg = `already on the latest version, but its dependencies were not installed (${errText(e)})`);
      return (finalMsg = await goBack(root, before, `the update's dependencies were not installed (${errText(e)})`));
    }
    if (same) return (finalMsg = "already on the latest version");
    onStatus("validating build...");
    try {
      for (const entry of entries) await runAsync(root, process.execPath, ["build", entry, "--target=bun", "--external", "react-devtools-core", "--outfile=/dev/null"]);
      return (finalMsg = "updated from git");
    } catch (e) {
      return (finalMsg = await goBack(root, before, `update does not build (${errText(e)})`));
    }
  } catch (e) {
    return (finalMsg = `not updated (${errText(e)}); restarting with the current code`);
  }
}

/** Back to `commit` and its dependencies. --keep, never --hard: it refuses rather than lose uncommitted changes. */
async function goBack(root: string, commit: string, why: string): Promise<string> {
  try {
    await runAsync(root, "git", ["reset", "--keep", commit]);
  } catch (e) {
    return `${why}; could not go back to the previous version (${errText(e)})`;
  }
  try {
    await install(root);
  } catch (e) {
    return `${why}; went back to the previous version, but not its dependencies (${errText(e)})`;
  }
  return `${why}; went back to the previous version`;
}

/** Runs after the UI has closed: the overlay already updated, so this app ends and the supervisor
 * (main.tsx) starts a new one with the same arguments. The old process really goes away. */
export function restartPhx(): never {
  if (finalMsg !== undefined) console.log(`phx: ${finalMsg}`);
  process.exit(RESTART_CODE);
}
