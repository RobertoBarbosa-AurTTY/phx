import { execFile } from "node:child_process";
import { existsSync, mkdirSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";

/** Logos are downloaded once and kept here, never in the repository: they belong to their brands. */
const CACHE = join(homedir(), ".local", "state", "phoenix-a", "logos");
const file = (name: string) => readdirSync(CACHE).find((f) => f.replace(/\.[a-z]+$/, "") === name);

/** The file of a logo ("nextjs", "lucide/user"), fetched on its first use. `dark`: the version for dark grounds, when there is one. */
export async function iconFile(script: string, icon: string, dark = false): Promise<string | undefined> {
  mkdirSync(CACHE, { recursive: true });
  const name = icon.replaceAll("/", "_");
  if (!file(name)) await promisify(execFile)("python3", ["-I", script, CACHE, `${name}:${icon}`], { timeout: 30_000 }).catch(() => undefined);
  const found = (dark && file(`${name}_dark`)) || file(name);
  return found && existsSync(join(CACHE, found)) ? join(CACHE, found) : undefined;
}
