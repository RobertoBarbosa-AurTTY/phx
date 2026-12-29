# Working on phx

phx (Phoenix A) is a chat for Claude Code and other models, in the terminal (`phx`) and in the browser (`phx-web`), with
the same engine. Bun and TypeScript; React + Ink in the terminal, Next.js in the web; Python for the books and the voice.

Before proposing a feature or undoing something odd, read `docs/PRD.md` (what phx is for) and `docs/DECISIONS.md` (why it is
made this way). What is marked **a confirmar** there
is not decided: ask the user, do not assume. **Falta** is decided, but the code does not do it yet.

## Rules

1. **Before saying a change is done, run `bun run check`** (about a minute). It runs every check: types, unit tests, the web's
   engine, the studio, the knowledge engine, and the terminal and the web's window end to end. If it says that a part was NOT CHECKED, say so too.
2. A fix comes with a test that fails without it.
3. The tests use a fake `claude` and temporary folders. Never make them call a real model or touch the user's files.
4. Ask every time, before: a commit, a push or anything in production; deleting; changing a database; spending on a paid model;
   installing a package. An earlier yes does not cover the next one.
5. The terminal and the web weigh the same: a feature is done when it works in both, unless it only makes sense in one.
6. The repository is meant to become public. Nothing of the company, of people or under someone's copyright goes in.

## What must not break

- **Masking.** What the user sends goes through `src/lib/redact.ts` first; what the MCPs send out, through `redact` or
  `mcp/mask.ts`. A new way out needs it too.
- **Permission.** What spends money, sends code out or changes the user's files asks first. Do not add such a tool to `--allowedTools`. What
  "always allow" never covers is in `src/lib/alwaysAsk.ts`: a new dangerous command or tool goes there, with a test.
- **Work projects.** In a folder marked with `/work`, code never goes to DeepSeek.
- **The user's folder.** `delegate_code` works on a copy; only `apply_delegation` changes the folder. Deleted conversations go to the
  trash, never away for good.
- **The open project is not trusted.** Start Bun processes with `bunMcp()`, or with `--config` as `src/main.tsx` does: a plain
  `bun run` executes the `bunfig.toml` of the folder.
- **The web has no login.** Every route starts with `refuse`, and the site listens only on 127.0.0.1.
- **Saved data.** Files in `~/.config/phoenix-a`, `~/.local/state/phoenix-a` and the shared database are read by the user's other
  computers. Changing a format needs a step in `src/lib/migrate.ts`.
- **One line of `src/lib/system.ts`**, `join(configDir, "config.json")`, is replaced by the web's engine: keep it as it is.

## Where to look

| To change | Read or start in |
|---|---|
| anything in the terminal | `docs/ARCHITECTURE.md`: layers, state, recipes |
| anything in the web | `docs/WEB.md`, then `web/AGENTS.md` and `web/CLAUDE.md` |
| what the chat does (sending, queue, permission, tabs) | `src/ui/hooks/`: it changes the terminal **and** the web |
| the status bar | `statusRow` in `src/ui/chrome.ts` (terminal) and `web/src/components/status-bar.tsx` (web) |
| a slash command | recipe in `docs/ARCHITECTURE.md`; the web's part in `docs/WEB.md` |
| a model or backend | `src/providers/`, "Backends" in `docs/ARCHITECTURE.md` |
| the DeepSeek economy | `src/providers/orchestrator.ts`, `mcp/deepseek.ts` |
| tickets, agents, flows | `src/lib/tickets.ts`, `src/lib/agents.ts`, `src/lib/flows.ts` |
| the security audit (read-only checks of the code) | `src/lib/security.ts`, `src/lib/securityReport.ts` (the report), `scripts/audit.ts`, the `secaudit` agent; D28 |
| the security attacker (live attacks on a running target) | `src/lib/attack.ts` (probes, orchestrator), `src/lib/crawl.ts` (the spider / attack surface), `scripts/attack.ts` (`bun run attack <url>`), the Attack mode in `web/src/components/security/attack.tsx`; scope lock in `src/lib/repeater.ts`; D28 |
| the agents at work (block in the chat, bar above the input) | `src/state/team.ts`, `src/view/teamRows.ts` (terminal), `web/src/components/chat/team.tsx` (web) |
| sync between computers | `src/lib/sync.ts`, `src/lib/syncStore.ts` |
| the search in the books | `knowledge/README.md` |
| the `/learning` panel | `docs/LEARNING.md` (terminal), `docs/WEB.md` (web) |
| folders, numbers, dates, JSON lines, note headers, small MCP servers | they exist: `src/lib/paths.ts`, `format.ts`, `jsonl.ts`, `frontmatter.ts`, `src/mcp/stdio.ts`. Do not write another |

## Conventions

- Code, comments, commands and the terminal's interface are in English. The web mixes both: follow the screen you are changing.
  `docs/PRD.md` and `docs/DECISIONS.md` are in Portuguese, because the user is the one who confirms them.
- Comments say why, not what. Drawing is made of pure functions; state and effects live in hooks.
- Commits follow Conventional Commits.
- When a decision is made or changed, add it to `docs/DECISIONS.md`. When a file named in the docs moves, `bun test` complains: fix the text.
