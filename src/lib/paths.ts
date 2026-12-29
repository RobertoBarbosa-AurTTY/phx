/** Where phx keeps its files. Everything that builds one of these folders asks here, so XDG_* works the same everywhere. */
import { cpSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";

const base = (variable: string, ...home: string[]) => join(process.env[variable] || join(homedir(), ...home), "phoenix-a");

/** ~/.config/phoenix-a: settings, keys, agents and flows. */
export const configPath = (...parts: string[]) => join(base("XDG_CONFIG_HOME", ".config"), ...parts);
/** ~/.local/state/phoenix-a: what this computer remembers (history, counters, logs). */
export const statePath = (...parts: string[]) => join(base("XDG_STATE_HOME", ".local", "state"), ...parts);
/** ~/.local/share/phoenix-a: tickets, study, notes and memory. */
export const dataPath = (...parts: string[]) => join(base("XDG_DATA_HOME", ".local", "share"), ...parts);
/** ~/.cache/phoenix-a: what can be made again. */
export const cachePath = (...parts: string[]) => join(base("XDG_CACHE_HOME", ".cache"), ...parts);
/** ~/.cache/deepseek: written by mcp/deepseek.ts, read by the panels. Always there, whatever XDG_CACHE_HOME says. */
export const deepseekPath = (...parts: string[]) => join(homedir(), ".cache", "deepseek", ...parts);

/**
 * phx's own folder `name`. Whoever kept it in an Obsidian vault (phx did, before) gets a copy on the first
 * use, from the first vault that has that folder; the vault is left as it was, and files already here win.
 * It runs before anyone can read the folder, so /sync never takes a file not yet copied for a deleted one.
 */
export function ownDir(name: string, vaultFolder: string[], home = homedir(), target = dataPath(name), marker = dataPath(`.imported-${name}`)): string {
  if (existsSync(marker)) return target;
  const source = [join(home, "Obsidian Vault"), join(home, "Documents", "Obsidian Vault")].map((v) => join(v, ...vaultFolder)).find((f) => existsSync(f));
  if (source) {
    cpSync(source, target, { recursive: true, force: false, preserveTimestamps: true });
    mkdirSync(dirname(marker), { recursive: true });
    writeFileSync(marker, `${source}\n`);
  }
  return target;
}
