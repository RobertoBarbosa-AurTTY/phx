# Architecture

How Phoenix A is put together, and where to change things. This is about the terminal and the engine; the browser version
is in `docs/WEB.md`. Why it exists is in `docs/PRD.md`, and why it is made this way in `docs/DECISIONS.md`.

## The big picture

```
main.tsx ── supervisor: runs app.tsx, starts a fresh one on ctrl+r (exit 75)
app.tsx ── reads config, builds the initial AppState, renders <App>
   │
   ▼
ui/App.tsx ── composition root (≈80 lines): wires the four pieces below and prints rows
   │
   ├── ui/app/controller.ts   useController(): all state + feature hooks, returned as `Ctl`
   ├── ui/app/screen.ts       useScreen(ctl): every row to print, geometry, mouse hit map
   ├── ui/input/keyboard.ts   useKeyboard(ctl, screen): routes keys
   └── ui/input/mouse.ts      useMouse(ctl, screen, emitter): clicks, wheel, selection, focus
```

Data moves in one direction:

```
backend process ──events──▶ useSessions ──dispatch──▶ reducer (state/) ──▶ useScreen ──rows──▶ Ink
       ▲                                                                       │
       └────── send / respond ◀── feature hooks ◀── input routers ◀── keys, clicks (hit map)
```

**The web runs this same controller.** `web/engine/server.ts` calls `useController` without a terminal, so everything in
`ui/hooks/`, `ui/input/`, `state/` and below serves both; only what draws (`screen.ts`, `view/`, `ui/overlays/`, `chrome.ts`) is
the terminal's alone. The engine reaches functions by name and replaces one line of `lib/system.ts`: see `docs/WEB.md`.

There are three layers, and each one only imports from the layers under it. Two exceptions:
the type-only declarations in `ui/app/types.ts` are shared by all UI code, and `lib/logs.ts` and
`lib/sourceRefs.ts` use the text primitives in `text/segments.ts`.

| Layer | Folders | Rule |
|---|---|---|
| **Domain** | `claude/`, `providers/`, `lib/`, `state/` | No React and no UI. Processes, files, parsing, the reducer. |
| **Rendering** | `text/`, `view/`, `ui/chrome.ts`, `ui/sidebarRows.ts`, `ui/overlays/` | Pure functions from data to `Row[]`. No state and no side effects. |
| **Interaction** | `ui/hooks/`, `ui/input/`, `ui/app/` | React hooks own state and actions. Routers map keys and clicks to actions. |

## Where each thing is

| Subject | Files |
|---|---|
| Folders, numbers and dates, JSON lines, note headers | `lib/paths.ts`, `lib/format.ts`, `lib/jsonl.ts`, `lib/frontmatter.ts`: use these, do not write another |
| Config, git, `!` commands | `lib/system.ts` |
| Claude Code's process and its protocol | `claude/session.ts`, `claude/streamJson.ts` (the only file that knows the shape of stream-json) |
| Saved conversations | `claude/history.ts` (one folder), `claude/allHistory.ts` (every folder and agent), `providers/grokHistory.ts` |
| Masking (LGPD) | `lib/redact.ts`, with the user's own terms (`/filter terms`); `mcp/mask.ts` hides more for the DeepSeek MCP |
| The team of agents: roles, limit and when to use it | `lib/team.ts`; each agent is asked for (`lib/alwaysAsk.ts`) |
| What "always allow" never covers | `lib/alwaysAsk.ts`: read by `useSessions`, and given to Claude Code as `ask` rules |
| Agents, flows, tickets, notes | `lib/agents.ts`, `lib/flows.ts`, `lib/tickets.ts`, `lib/notes.ts` |
| Memory | `lib/memory.ts` (what is kept and what a new conversation gets), `mcp/memory.ts` (the agent's tools), `lib/sessionNotes.ts` (the history tab); `lib/conversations.ts` (phx's copy of each conversation), `claude/saved.ts` (reopening one) |
| What was spent | `lib/usage.ts` (per answer), `lib/trace.ts` (per call), `lib/dashboard.ts` (ctrl+d), `lib/history.ts` (ctrl+h), `lib/delegations.ts`, `lib/usageReport.ts` (Claude's `/usage`) |
| Free model | `lib/freeQuota.ts`, `lib/prune.ts`, `lib/roll.ts`, `proxy/server.ts` |
| Replies and side questions | `lib/reply.ts`, `lib/aside.ts` |
| MCP servers | `mcp/deepseek.ts` at the root; `src/mcp/tickets.ts` and `src/mcp/radar.ts` over `src/mcp/stdio.ts`; `lib/bunMcp.ts` starts them without the open project's `bunfig.toml` and `.env` |
| Learning | `lib/learning.ts`, `bench/run.ts`, `bench/tasks.ts`: see `docs/LEARNING.md` |
| Focus mode, `/nvim`, `/test` | `lib/focusMode.ts`, `lib/nvim.ts`, `lib/testRunner.ts` |
| Terminal, clipboard, notifications | `lib/terminal.ts`, `lib/clipboard.ts`, `lib/notify.ts` |
| Text into rows | `text/markdown.ts`, `text/highlight.ts`, `text/widgets.ts`, `text/canvas.ts` |
| Look | `theme.ts`, `ui/icons.ts`, `view/mascot.ts` |

## Rendering model

Ink is used only as a row printer. Everything on screen is first laid out in plain TypeScript as
`Row[]` (`text/segments.ts`): a row is a list of styled segments (`Seg`). Then `<Rows>`
(`ui/RowLine.tsx`) prints them. This keeps layout testable and avoids Ink's flexbox for
anything complex.

A segment or a whole row can carry an **action id** such as `"tool:<id>"` or `"perm:y"`. After
each render, `useScreen` records where every action landed (`app/hits.ts`). A click looks up the
action under the pointer and runs it through `input/actions.ts`. The same ids also work from the
keyboard: ⏎ on a selected chat row runs its action.

**Images.** Terminals like Alacritty cannot draw real images, so pictures are drawn with "▀"
half-blocks: each cell is two pixels, one as the foreground and one as the background. Pasted
screenshots get their preview in `lib/image.ts`. Images the agent shows with `![alt](path)` are
handled in `lib/imagePreview.ts`:
- the path is looked up in the tab's cwd;
- the preview is built in the background and cached, and the chat redraws when it is ready;
- `img:<path>` opens the file in a desktop viewer (viewnior or feh first, xdg-open last).

Screen rows, from top to bottom (`app/screen.ts`):

```
0–1    header (tabs)                                   chrome.ts headerRows
2…     sidebar │ chat pane                             sidebarRows.ts │ view/chatRows.ts or overlays/
             │   logs panel (when open)                view/logsRows.ts
             │   completion list, attachments, quote   chrome.ts listRows / replyBar
             │   agents at work (while there are any)  view/teamRows.ts teamBar
             │   input                                 chrome.ts inputRows
last   status bar                                      chrome.ts statusRow
```

When an overlay is open, it replaces the chat rows. `overlays/index.ts` picks the renderer.

## State

| Where | What | Persisted |
|---|---|---|
| `state/types.ts` + `state/reducer.ts` | tabs, blocks of each conversation, settings, plan limits | settings and tab dirs → `~/.config/phoenix-a/config.json` (in `useWorkspace`) |
| `ui/hooks/useViewState.ts` | focus, open overlay, input editor and history, scroll, selection, sidebar cursor, attachments | no |
| feature hooks | their own refs and caches (sessions map, log stream, flow runner state, file lists) | no |

The reducer is the only place conversation data changes. Hooks call `dispatch`.

`core.stateRef` always holds the latest state. Use it in callbacks that outlive a render, such
as session events, timers and async file work. For the same reason, `useSessions` subscribes
each backend once and reaches the current render's functions through a `latest` ref. That way
an event never runs a stale closure.

## Feature hooks (`ui/hooks/`)

Each hook owns one feature: its state, its actions, and its effects. `app/controller.ts` creates
them in dependency order. A hook only receives hooks created before it:

```
useAppCore ─ useViewState ─ useSessions ─ useFlows ─ useTickets ─ useAgents
                                                   └ useFileEditor, useLogsPanel, useCodeEdit, useWorkspace
```

| Hook | Owns |
|---|---|
| `useAppCore` | reducer state, active tab, theme, `findTab`, `notice` (one-line system message) |
| `useViewState` | UI-only state (see above), the animation frame, window focus |
| `useSessions` | one Claude Code session per tab, `send` (LGPD filter, queued context, images), message queue, permission answers, session events → actions, desktop notifications |
| `useFlows` | flows: trigger cards, running steps (`$` here, text by Claude), waiting for turns |
| `useTickets` | open tickets and history for the project, status changes (tells Claude, fires flows, pushes to the database) |
| `useAgents` | agent list, picker, switching agent |
| `useFileEditor` | the .md editor overlay shared by agents, tickets and flows |
| `useLogsPanel` | log stream (docker or command), error selection, "investigate" |
| `useCodeEdit` | the code editor inside bubbles (permission, applied edit, code block) |
| `useWorkspace` | tabs, new conversation, undo, settings that restart idle sessions, saving config |

**Session events and later hooks.** `useSessions` is created before tickets and flows, but its
events must reach them. It calls `listeners` (`ticketsChanged`, `ticketEvent`, `turnEnd`), and
`useTickets` and `useFlows` fill those in on every render.

**Agents (Claude Code's subagents).** Their own messages are left out of the chat. What shows how they are doing are the
CLI's `task_*` system messages, which `claude/streamJson.ts` turns into `agent-started`, `agent-progress`,
`agent-background` and `agent-ended`; shells and monitors send the same messages and are ignored. `state/team.ts` keeps them in a
`team` block: one per user message, changed in place and drawn below the answer, which it does not split (nor its undo).

- An agent in the background outlives the turn and dies with the session's process. Before restarting a process, ask
  `isWorking(tab)`, not only `tab.busy`. Whoever stops one dispatches `agents-stopped`.
- `QUIET_MS` (90 s) without a new action turns it yellow. It is only a warning: a long test is quiet too.
- The block lives in memory: a conversation opened again does not have it.

**The queue, stop and edit.**

- While a turn runs, `feed` (`useSessions`) writes each queued message to Claude's stdin with a `uuid`. With
  `--replay-user-messages` the CLI echoes it back when it takes it in (`delivered`), and only then does it leave the
  queue and enter the chat. One it did not reach runs as the next turn.
- With agents running, `interrupt` ends the process instead: an interrupt leaves them working.
- Stopping marks the tab `held` and takes back what was sent and not taken in (`cancel_async_message`).
- Editing restarts the session with `--resume-session-at <answer before the prompt> --fork-session`
  (`rewindPoint` in `claude/history.ts`): the original session file is kept. Only prompts with a `uuid` in the
  transcript can be edited, which leaves out Grok and messages taken in mid-turn (until the conversation is opened again, if the file has them).

**Permission requests** can arrive together (several agents). The tab shows one and keeps the others in `waiting`; answering
brings the next, and the end of the turn or of the process drops them all.

**Talking to Claude without sending a message.** Use
`dispatch({ type: "add-context", tabId, text })`. The text is prepended to the next message the
user sends. Undo, manual edits, ticket changes and secrets all use it, so Claude does not act on
stale information.

## Input routing (`ui/input/`)

`keyboard.ts` decides who gets a key, in this order:

1. key bursts (several keys arriving in one chunk) are split up;
2. ctrl+q and ctrl+c always work;
3. an open overlay takes every other key (`overlayKeys.ts`);
4. the bubble code editor, while it is open (`paneKeys.ts` `codeEditKeys`);
5. global shortcuts (^k ^g ^b ^l ^t ^n ^v, alt+1…9, ⇧tab, pgup/pgdn);
6. a pending permission request (y / Y / n / e);
7. the focused pane: input, chat, sidebar or logs (`paneKeys.ts`).

| File | Does |
|---|---|
| `keyboard.ts` | the order above, bracketed paste, F1 (read from raw stdin) |
| `paneKeys.ts` | keys per pane, `cycleFocus` |
| `overlayKeys.ts` | keys per overlay, ⏎ in one-line prompts |
| `composer.ts` | submit (`!shell`, `/command`, message or queue), ctrl+v paste, accepting a completion |
| `slashCommands.ts` | Phoenix A's own `/commands` |
| `palette.ts` | ctrl+k entries |
| `suggestions.ts` | `/` and `@` completion ranking (pure) |
| `actions.ts` | click action ids → actions |
| `mouse.ts` | drag-select and copy, wheel, clicks, window focus reports |

## Backends

- `claude/session.ts`: `claude -p` with stream-json in both directions. Permission requests
  arrive as `control_request can_use_tool` and are answered with `control_response`.
- **DeepSeek** (`providers/deepseek.ts`) is not a separate backend: it is the same Claude Code
  session with `ANTHROPIC_BASE_URL` pointed at DeepSeek's Anthropic-compatible API, so tools,
  permissions and resume behave as with Claude. The key comes from `$DEEPSEEK_API_KEY` or
  `~/.config/phoenix-a/deepseek.key` (mode 600, written by `/deepseek` or the model picker).
- **DeepClaude, the orchestrator** (`providers/orchestrator.ts`): Claude Sonnet (or Opus, chosen per tab as "DeepClaude Opus") plus the `deepseek`
  MCP (`mcp/deepseek.ts`, run with the same Bun as phx, away from the project's `bunfig.toml` and `.env`) and a routing rule appended to the system prompt. It is an
  economy mode: `economyOn(state.limits)` is true from `ECONOMY_AT` (70%) of the weekly plan until
  the week resets; below that the session starts as plain Claude, with neither the rule nor the MCP.
  `ui/hooks/usePlanUsage.ts` reads the plan at startup and every 5 minutes (`claude -p /usage`,
  free), and `getSession` restarts an idle session (resuming it) when the mode it started with no
  longer matches. When the mode is on, phx wires both into the session itself (one `--mcp-config`
  shared with the tickets MCP), so it works the same on every machine. The text-only tools run
  without asking; `delegate_code` asks.
  `delegate_code` never touches the user's folder: the executor works in a git worktree under
  `~/.cache/deepseek/work/` made from the current state (uncommitted and untracked files
  included, `node_modules`/`.venv` linked), the MCP runs `test` there itself and keeps the result as
  `~/.cache/deepseek/patches/<id>.patch`; `apply_delegation` (asks) applies it with `git apply`.
  In a folder marked with `/work` (`lib/workProjects.ts`, per machine in
  `~/.local/state/phoenix-a/work.json`) `delegate_code` and `apply_delegation` are denied,
  because the executor sends code unmasked; the text tools mask first and stay on.
- **Free model** (`providers/sandbase.ts`): the same Claude Code session pointed at SandBase through
  the local proxy (`proxy/server.ts`). Keys A (`sandbase.key`) and B (`sandbase-b.key`) are one pool:
  `freeDailyLimit()` is 200 per key, the proxy's `auth` hook picks A until 200 requests in the UTC
  day and then B, and `fallbackAuth` retries a 429 once on the other key. It is the only backend
  that rolls a long session into a brief (`lib/roll.ts`, at ~40k): it has no prompt cache.
  Claude and DeepSeek never roll; Claude Code compacts them itself.
- **Grok** (`providers/grok.ts` on top of `providers/acp.ts`): `grok agent stdio`, spoken to over
  the Agent Client Protocol. `providers/index.ts` picks the ACP provider from the model name
  (`grok`, `grok:<model>`, `grok-…`); its session ids carry the `grok:` prefix, so Claude never tries
  to resume one and vice versa. Tool calls are mapped to Claude Code's names (Write, Edit, Read,
  Bash) so diffs, undo and "always allow" work unchanged. Asides are refused on Grok (they rely on
  restoring Claude's JSONL).
- **Model picker** (`/model`, the palette, or a click on the model in the status bar):
  `providers/models.ts` lists the choices and checks whether each backend can run;
  `ui/input/models.ts` opens it and applies a choice; "other…" accepts any model name.
- **Each tab has its own model** (`Tab.modelOverride`, saved per directory as `tabModels` in the
  config). This way one tab can talk to Claude, another to Grok or DeepSeek at the same time.
  `isKnownModel` decides what a tab may keep; retired backends saved from older versions fall back
  to DeepClaude. Always ask
  `tabModel(tab, state, agentModel)` (in `state/reducer.ts`) which model a tab uses, so the
  session, the input placeholder, the status bar and the usage button agree.
- The session exposes `send`, `respond`, `interrupt`, `stop`, `subscribe`, typed as `Session`
  (`ClaudeSession | AcpSession`) in `ui/app/types.ts`.
- **Restart** (`ctrl+r`, `lib/restart.ts`): pull, install from the lockfiles, check the build (going back if either fails, with uncommitted changes kept), then the app exits with
  `RESTART_CODE` (75) and the supervisor in `main.tsx` starts a new one. Bun has no `exec`, and
  spawning the new app from the old one kept every previous app alive.
- `claude/edits.ts` has the edit-tool helpers: which file a tool writes, snapshots for undo,
  restoring a turn, and the editable field of a tool call.

## Recipes

**A new slash command**
1. Add `{ name, description }` to `LOCAL_COMMANDS` in `ui/app/commands.ts` (for completion).
2. Handle it in `ui/input/slashCommands.ts`. Put the real work in the feature hook it belongs to.
3. Optionally, add a palette entry in `ui/input/palette.ts` and a line in the help
   (`ui/overlays/simple.ts`).

**A new overlay**
1. Add its variant to `Overlay` in `ui/app/types.ts`.
2. Write a pure renderer in `ui/overlays/` and add it to the switch in `overlays/index.ts`. Put
   any data it needs in `OverlayContext`.
3. Handle its keys in `ui/input/overlayKeys.ts` and its buttons in `ui/input/actions.ts`.

**A new clickable thing**
Put `action: "mykind:<arg>"` on the segment or row and add `case "mykind"` to
`ui/input/actions.ts`. The hit map picks it up on its own.

**A new chat block type**
Add it to `Block` in `state/types.ts`, create or update it in `state/reducer.ts`, and draw it in
`view/chatRows.ts`.

**A new MCP server**
1. Write it in `src/mcp/` with `serveTools` (`src/mcp/stdio.ts`) and test it like `src/mcp/stdio.test.ts`.
2. Start it in `claude/session.ts` with `bunMcp()`, never with a plain `bun run`: that would execute the `bunfig.toml` of the open project.
3. List in `--allowedTools` only the tools that neither spend money, nor send code out, nor change the user's files. The others ask.

## Debugging

- `CTUI_DEBUG=/tmp/phx.log phx` logs every key, focus change and notification decision as JSON
  lines.
- `CTUI_NO_KITTY=1` turns off the kitty keyboard protocol. `CTUI_INCR=1` turns on Ink's
  incremental rendering (off by default because it garbles row 1 with kitty).
- `XDG_CONFIG_HOME=<dir>` (and `CTUI_TICKETS=<dir>`) run with a throwaway config, agents, flows
  and tickets. Use them for UI tests that must not touch your real setup.

## Sync between computers

`lib/sync.ts` + `ui/hooks/useSync.ts`. Optional: on only when `~/.config/phoenix-a/neon.url` holds a
Neon Postgres connection string. Tables `settings` (key → JSON text), `files` (path, content, hash,
tombstone), `tickets` (uid, id, project, status, note content, machine), `secrets` and `machines`,
created on first use.

- Synced: `SYNCED_SETTINGS` (theme, default model, effort, details, agent, filter, tickets), the
  `.md` files of the global `agents/` and `flows/`, the study folder of the Tutor agent with its
  subfolders (`lib/study.ts`: `CTUI_STUDY`, else `Estudos/Phoenix A` in the Obsidian vault, else
  `~/.local/share/phoenix-a/study`; progress, mistakes, session notes, article drafts), and the `tickets` table (the local
  ticket notes are its offline copy; open/status changes are also pushed right away). Tabs,
  sidebar, caches and conversations stay local.
- API key files (`lib/secrets.ts`: deepseek, sandbase, sandbase-b) go to `secrets` encrypted
  with AES-256-GCM, key derived (scrypt) from the neon.url text: a database copy alone does not
  reveal them, and every computer must use the same neon.url. A key missing here is pulled, never
  deleted elsewhere; both changed → newer wins. Pulled files get mode 600.
- Merge is three-way against the last sync's state (`~/.local/state/phoenix-a/sync.json`): one side
  changed → it wins; both → newer wins, and for agents/flows the loser is kept as
  `<name> (conflict <machine>).md`. Tickets use `uid` as the key; two machines that took the same
  number are renumbered deterministically.
- When: on open, 3 s after a synced setting changes, when a local file changed (20 s local check),
  every 10 min while the window has focus, and right away when a ticket is opened or changes status.
  Neon suspends when idle, so no constant polling.
- `machines:` in a flow's frontmatter limits where it runs (`flowRunsOn`). `/sync`, `/sync name <x>`;
  `⟳` in the status bar (red "offline" on failure).
- The `-pooler` endpoint is PgBouncer: queries run with `prepare: false`.
- `SyncEngine` takes its folders, state file and store as `SyncEnv`; `lib/syncStore.ts` has the
  Postgres store and an in-memory one. `lib/sync.test.ts` runs two machines against one memory
  store (no network, no real config, no desktop trash).

## Data migration

`lib/migrate.ts` moves data written by the old Portuguese version to the English names, once.
Every rename is a pure, idempotent text transform, applied the same way to local files, to the sync
state (`sync.json`) and to the database, so after migrating sync sees nothing to move.

- `migrateLocal` runs from `app.tsx` at startup: the global `agentes/` and `orquestracao/` folders,
  untouched starter agents, flow and ticket frontmatter, per-machine state files, `config.json`, and
  the DeepSeek and triage MCP caches and config. A `layout` file in the state folder makes later
  starts cheap.
- `migrateProject` runs when a project's agents or flows are loaded (`.phoenix-a/` folders).
- `migrateRemote` runs at the start of a sync, guarded by a `_layout` row in the `settings` table.
  Machines on an older version no longer understand the migrated data, so all must be updated.
- `LAYOUT` is bumped when a migration step is added.

## Usage history (/spending)

`lib/usage.ts`: `useSessions` appends one line per answer to `~/.local/state/phoenix-a/usage.jsonl`
(model, provider, tokens, price when there is one, duration, machine, project). Sync uploads new
lines to the `usage` table (ids make re-uploads harmless). `/spending [days]` (`ui/input/reports.ts`)
reads every machine's rows from the database, or only the local file without one, and shows
`reportMarkdown(summarize(...))` as a Markdown message (`add-report`).

## Radar (Grok as a scout)

`src/mcp/radar.ts` is a hand-rolled stdio MCP server like `src/mcp/tickets.ts`, started by
`ClaudeSession` when `radarAvailable()` (`grok --version` works). `radar_search` is not in
`--allowedTools`, so the usual permission card asks before each call. `lib/radar.ts` builds the
prompt, runs `grok -p … --json-schema … --permission-mode plan --no-memory --output-format json` in
a temp folder, and parses the result: Grok's `structuredOutput` when valid; otherwise its text holds
several objects (drafts and progress notes written while it searched, then the real answer), so the
object with the most real items wins and draft items ("Placeholder", "Fetching…") are dropped. A
daily cap (`takeRadarCall`, local midnight) protects the Grok plan.

## Knowledge Engine (the user's books)

A Python package in `knowledge/` (its own `.venv`, made by `knowledge/setup.sh`) indexes the PDFs
in `library/` into `~/.cache/phoenix-a/knowledge/index.sqlite`: page texts, chunks, an FTS5 index and
an embedding per chunk. Search is hybrid (BM25 + multilingual embeddings, fused by reciprocal rank,
then a cross-encoder rerank); details and the retrieval eval in `knowledge/README.md`.

- **Claude**: `ClaudeSession` starts the `library` MCP (`knowledge/phx_knowledge/server.py`, the
  official Python MCP SDK) when `knowledgeAvailable()` (venv and index exist). Its three tools only
  read the local index, so they are in `--allowedTools`; `KNOWLEDGE_PROMPT` (in `lib/knowledge.ts`)
  tells every agent to search the books for code and design problems and to cite
  `library:<slug>#p<page>`.
- **The user**: `linkify` (`lib/sourceRefs.ts`) turns those citations into `book:<page>:<slug>`
  links. They open the `reader` overlay (`ui/overlays/reader.ts`, keys in `ui/input/reader.ts`),
  which reads the `docs` and `pages` tables directly with `bun:sqlite`. `/library` opens it too. It is
  the one full-screen overlay: while it is open `app/screen.ts` drops the sidebar, input and logs.
  Those two tables are the contract between `store.py` and `lib/knowledge.ts`.

## Tests

`bun run check` (`scripts/check.ts`) runs everything below, plus the types of phx, web and studio and the
studio's own tests, and says what could not be checked on this computer. `scripts/hooks/pre-push` runs it on
the commits being pushed; `bun install` turns that hook on.

`knowledge/.venv/bin/python -m unittest discover -s knowledge/tests`: the engine without models.
`knowledge/.venv/bin/python -m phx_knowledge.cli eval`: retrieval quality against known pages.

`bun test`: the `*.test.ts` files beside the code of phx and of the web. `web/engine/server.test.ts` starts the
web's real engine with the fake `claude` below and calls it through Next's routes, so a change in
`ui/app/controller.ts` that breaks the web shows up here. `src/docs.test.ts` fails when the documentation names a
file or a command that does not exist.

`bun run test:e2e` (needs tmux and python3, about 30 s): `e2e/flow.e2e.ts` runs the real phx in a
detached tmux pane against `e2e/fake-claude.py`, a fake `claude` that speaks stream-json, logs
everything phx sends and writes session transcripts like the real CLI. HOME, config, state and
tickets live in a temp folder (`e2e/harness.ts`). It covers sending, the queue (also behind a long
chat, where a timing bug once stalled it), esc, permission allow/deny, reopening a tab's
conversation after a hard close, and `/new`. The `.e2e.ts` name keeps it out of plain `bun test`.

`bun run test:window` (needs electron, Xvfb and python3, about 40 s): `e2e/window.e2e.ts` uses phx-web in its real
Electron window, on a screen of its own, with the same fake `claude` (`e2e/window.ts`). Three screens are compared with
the approved pictures in `e2e/screens`; after a change that is meant, look at the new ones and approve them with
`UPDATE_SCREENS=1 bun run test:window`.
