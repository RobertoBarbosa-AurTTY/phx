/** Neovim on phx's own terminal (`/nvim`), with the focus lock forwarded to it. */
import { execFile, spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const CURTAIN = fileURLToPath(new URL("./focus-curtain.lua", import.meta.url));

let server: string | undefined;
/** The lock reason the running Neovim is showing ("" = none). */
let shown = "";

/** Makes the running Neovim match the lock; called on every check, retries until it takes. */
export function syncNvimLock(reason: string | undefined): Promise<void> {
  const want = reason ?? "";
  const target = server;
  if (!target || want === shown) return Promise.resolve();
  const expr = want ? `v:lua.phx_lock('${want.replaceAll("'", "''")}')` : "v:lua.phx_unlock()";
  return new Promise((done) => {
    execFile("nvim", ["--server", target, "--remote-expr", expr], { timeout: 2000 }, (err) => {
      if (!err && server === target) shown = want;
      done();
    });
  });
}

/**
 * Runs Neovim until it quits. `file` is opened with the last answer beside it; without a file it
 * opens empty. The terminal must already be handed over.
 */
export async function runNvim(cwd: string, file: string, answer: string | undefined): Promise<void> {
  const dir = mkdtempSync(join(tmpdir(), "phx-nvim-"));
  const args = ["--listen", join(dir, "sock"), "-c", `lua dofile([==[${CURTAIN}]==])`];
  if (file && answer) {
    const notes = join(dir, "resposta.md");
    writeFileSync(notes, answer, { mode: 0o600 });
    args.push("-O", "--", file, notes);
  } else if (file) {
    args.push("--", file);
  }
  server = join(dir, "sock");
  shown = "";
  try {
    await new Promise<void>((done, fail) => {
      const child = spawn("nvim", args, { cwd, stdio: "inherit" });
      child.on("error", fail);
      child.on("exit", () => done());
    });
  } finally {
    server = undefined;
    rmSync(dir, { recursive: true, force: true });
  }
}
