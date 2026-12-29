import { fileURLToPath } from "node:url";

/** Empty: given to Bun with --config so it does not load the bunfig.toml of the project it starts in. */
export const BUNFIG = fileURLToPath(new URL("../../mcp/bunfig.toml", import.meta.url));

/**
 * The `--mcp-config` command for one of phx's own MCP servers, run by the Bun that runs phx. Servers start
 * in the user's project, where Bun would load that project's bunfig.toml (whose `preload` runs code) and
 * .env by itself: --config and --no-env-file keep both out. Every Bun MCP must go through here.
 */
export const bunMcp = (script: string): { command: string; args: string[] } => ({
  command: process.execPath,
  args: [`--config=${BUNFIG}`, "--no-env-file", "run", script],
});
