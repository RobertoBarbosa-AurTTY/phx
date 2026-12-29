/**
 * What an agent never does without asking, even after "always allow" (docs/PRD.md): git and deploys, deleting,
 * databases, paid models, installing and starting another agent. Looks at the text of the command, so it prefers to ask too much. It guards
 * against a hurried yes, not against an agent that hides what it does: a script on disk is not opened.
 */
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";

export type Danger = "git" | "production" | "deletes" | "database" | "paid" | "installs" | "agents";
export const DANGER_LABEL: Record<Danger, string> = {
  git: "changes git history or the remote",
  production: "reaches production or another machine",
  deletes: "deletes or throws work away",
  database: "touches a database",
  paid: "uses a paid model",
  installs: "installs or removes packages",
  agents: "starts another agent, which spends the plan faster",
};

/** `words` as whole words of the command, wherever they are: after a path (/bin/rm), sudo, xargs or bash -c. */
const word = (words: string) => new RegExp(`(?:^|[\\s;&|(){}\`/=$])(?:${words})(?=$|[\\s;&|)}\`])`, "i");
/** `tool` followed, in the same command, by one of `subs`: options may come between them. */
const sub = (tool: string, subs: string) => new RegExp(`(?:^|[\\s;&|(){}\`/=$])(?:${tool})\\s(?:[^\\n;|&]*\\s)?(?:${subs})(?=$|[\\s;&|)}\`])`, "i");

const RULES: [Danger, RegExp][] = [
  ["deletes", word("rm|rmdir|unlink|shred|trash|trash-put|rimraf|mkfs\\S*")],
  ["deletes", sub("gio", "trash|remove")],
  ["deletes", sub("find|fd", "-delete")],
  ["deletes", sub("git", "clean|restore|reset|rm|prune|gc|-D|branch\\s[^\\n;|&]*(?:-d|--delete)|tag\\s[^\\n;|&]*(?:-d|--delete)|stash\\s+(?:drop|clear)|worktree\\s+remove|checkout\\s[^\\n;|&]*(?:--|\\.|-f|--force)")],
  ["deletes", sub("docker|podman", "rm|rmi|prune|down")],
  ["deletes", /\b(?:rmtree|removedirs|rm_rf|rmSync|rmdirSync|unlinkSync)\b|\b(?:os\.(?:remove|unlink|rmdir)|fs(?:\.promises)?\.(?:rm|unlink|rmdir)|Remove-Item)\b/],
  ["production", /\bdeploy/i],
  ["production", word("ssh|scp|sftp|kubectl|helm|terraform|tofu|pulumi|ansible|ansible-playbook|heroku|flyctl|railway|wrangler|vercel|netlify|gcloud")],
  ["production", sub("render", "deploys?|services?|restart|jobs?|psql|ssh|blueprints?")],
  ["production", sub("npm|pnpm|yarn|bun|cargo|poetry|uv|gem|twine", "publish|upload|unpublish")],
  ["production", sub("docker|podman", "push")],
  ["git", sub("git", "commit|push|merge|rebase|cherry-pick|revert|am|filter-branch|filter-repo|update-ref|send-email")],
  ["git", sub("gh", "create|merge|close|delete|edit|review|comment|rerun|run|set|sync|api|archive|rename|upload|reopen")],
  ["database", word("psql|mysql|mariadb|sqlite3|sqlplus|mongo|mongosh|redis-cli|pg_restore|createdb|dropdb|neon|neonctl|supabase|flyway|liquibase|alembic")],
  ["database", /\b(?:insert\s+into|delete\s+from|merge\s+into|update\s+[\w".]+\s+set|truncate\s+(?:table\s+)?[\w".]+|(?:drop|alter|create)\s+(?:table|database|schema|index|view|role|user|type|column))\b/i],
  ["database", sub("prisma", "migrate|db")],
  ["database", sub("drizzle-kit|knex|typeorm|sequelize|sequelize-cli|manage\\.py|artisan|rails|rake", "push|migrate\\S*|migration\\S*|db:\\S+|flush|seed\\S*|schema:\\S+")],
  ["paid", /\bapi\.(?:openai|anthropic|deepseek|sandbase|x|mistral|groq)\.(?:com|ai)\b|\bopenrouter\.ai\b/i],
  ["paid", sub("bun|npm|pnpm|yarn", "bench")],
  ["installs", sub("npm|pnpm|yarn|bun", "i|install|ci|add|remove|rm|uninstall|update|upgrade|up|link|create|init")],
  ["installs", /(?:^|[;&|(\n])\s*yarn\s*(?=$|[;&|)\n])/],
  ["installs", sub("pip3?|pipx|uv|poetry|conda|mamba|python3?\\s+-m\\s+pip", "install|uninstall|add|remove|sync|update|upgrade")],
  ["installs", sub("cargo|go|gem|composer|brew|apt|apt-get|dnf|yum|apk|snap|flatpak|port", "install|add|get|require|remove|uninstall|purge|autoremove|update|upgrade|full-upgrade|reinstall")],
  ["installs", sub("sudo|pkexec", "pacman")],
  ["installs", sub("pacman|yay|paru", "-[SRU]\\w*|--sync|--remove|--upgrade")],
  ["installs", /\b(?:curl|wget)\b[^\n;]*\|\s*(?:sudo\s+)?(?:ba|z|da|fi)?sh\b/],
];

/** npx, bunx and the like download what the project does not have. */
const RUNNER = /(?:^|[\s;&|(){}`/=$])(?:npx|bunx|uvx|bun\s+x|pnpm\s+dlx|yarn\s+dlx|npm\s+exec)\s+((?:-\S+\s+)*)(\S+)/g;
function downloads(command: string, cwd: string): boolean {
  for (const [, , name] of command.matchAll(RUNNER)) {
    let dir = cwd;
    while (!existsSync(join(dir, "node_modules/.bin", name!))) {
      if (dirname(dir) === dir) return true;
      dir = dirname(dir);
    }
  }
  return false;
}

/**
 * For Claude Code's `--settings`: an "ask" rule wins over any "allow", so a project whose settings allow `git push` still
 * brings it to phx, where alwaysAsk() decides. Its rules match the start of a command, so these are the usual spellings only.
 */
const ASK = [
  ...["commit", "push", "merge", "rebase", "reset", "clean", "restore", "branch -D", "branch -d", "stash drop", "stash clear"].flatMap((c) => [`git ${c}`, `git -C * ${c}`, `git -c * ${c}`]),
  ...["rm", "rmdir", "unlink", "shred", "gio trash", "find * -delete", "find * -exec rm", "sudo", "bash -c", "sh -c", "ssh", "scp"],
  ...["gh pr create", "gh pr merge", "gh release create", "gh release delete", "gh repo create", "gh repo delete", "gh repo edit", "gh api", "kubectl", "terraform", "netlify", "vercel", "render", "docker push", "npm publish", "bun publish"],
  ...["psql", "mysql", "sqlite3", "mongosh", "redis-cli", "dropdb", "supabase", "neonctl"],
  ...["npm install", "npm i", "npm ci", "npm uninstall", "pnpm add", "pnpm install", "yarn add", "bun add", "bun install", "bun remove", "pip install", "uv add", "uv pip install", "cargo add", "cargo install", "pacman -S", "yay -S"],
].map((c) => `Bash(${c} *)`);
export const ASK_SETTINGS = JSON.stringify({ permissions: { ask: [...ASK, "mcp__deepseek__delegate_code", "mcp__deepseek__apply_delegation", "Agent", "Task"] } });

/** Tools of phx that spend or change the folder, and those of other MCP servers whose name says it changes something. */
function mcpDanger(name: string): Danger | undefined {
  if (name === "mcp__deepseek__delegate_code") return "paid";
  if (name === "mcp__deepseek__apply_delegation") return "deletes";
  if (/^mcp__(?:deepseek|tickets|library|radar)__/.test(name)) return undefined;
  const words = name.replace(/^mcp__/, "").replace(/([a-z])([A-Z])/g, "$1_$2").toLowerCase().split(/[^a-z]+/);
  const has = (list: string) => list.split(" ").some((w) => words.includes(w));
  if (has("delete remove drop destroy trash purge clear erase")) return "deletes";
  if (has("sql query execute migration migrations database insert upsert")) return "database";
  if (has("commit push merge rebase")) return "git";
  if (has("deploy publish release rollback restart suspend promote")) return "production";
  if (has("install uninstall")) return "installs";
  return undefined;
}

/** Why this tool call must be asked every time; undefined when "always allow" may cover it. */
export function alwaysAsk(toolName: string, input: Record<string, unknown>, cwd: string): Danger | undefined {
  if (toolName.startsWith("mcp__")) return mcpDanger(toolName);
  if (toolName === "Agent" || toolName === "Task") return "agents";
  if (typeof input.command !== "string") return undefined;
  // Quotes, escapes and line continuations do not change what runs.
  const command = input.command.replace(/\\\n/g, " ").replace(/["'\\]/g, "");
  return RULES.find(([, re]) => re.test(command))?.[0] ?? (downloads(command, cwd) ? "installs" : undefined);
}
