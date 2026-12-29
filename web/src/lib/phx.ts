import "server-only";
import { execFile } from "node:child_process";
import { homedir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";

/** Where phx is on this computer. */
export const PHX_DIR = process.env.PHX_DIR ?? join(homedir(), "phoenix-a");
const run = promisify(execFile);

/**
 * Runs an expression with phx's own code and returns its JSON. phx is a Bun program, so its modules run
 * in Bun, not here; this way every number has one source, the same as in the terminal.
 * `modules` (under phx's src/) are merged into `m`. They and `expression` are fixed in our code: never build them from a request.
 */
export async function fromPhx<T>(modules: string[], expression: string): Promise<T> {
  const imports = modules.map((file) => `...(await import(${JSON.stringify(join(PHX_DIR, "src", file))}))`);
  const script = `const m = { ${imports.join(", ")} }; process.stdout.write(JSON.stringify(${expression}));`;
  const { stdout } = await run("bun", ["-e", script], { cwd: PHX_DIR, timeout: 10_000, maxBuffer: 16 << 20 });
  return JSON.parse(stdout) as T;
}
