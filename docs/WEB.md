# phx-web

How the browser version is put together, and where to change things. To install and use it, see `web/README.md`.
For what it shares with the terminal, see `docs/ARCHITECTURE.md`.

## The big picture

The web is not a second phx. It is phx's own controller, `src/ui/app/controller.ts`, running without a terminal:

```
page (React) ──asks (POST /api/phx/ask)──▶ Next routes ──socket file──▶ engine (Bun) ──▶ claude, grok…
     ▲                                          │                          │
     └────patches (SSE /api/phx/events)─────────┴──────────────────────────┘
```

| Piece | File | Runs in |
|---|---|---|
| The page | `web/src/components/shell.tsx`, with `use-engine.ts` keeping the live state | browser |
| The routes | `web/src/app/api/` | Next (Node 24+) |
| The bridge | `web/src/lib/engine-client.ts`: starts the engine, calls it, refuses other sites | Next |
| The engine | `web/engine/server.ts`: phx's state → patches, the page's asks → phx's calls | Bun, its own process |
| The contract | `web/src/lib/engine.ts`: `Patch`, `EngineState`, `Ask` and the pure `applyPatch` | both sides |
| The window | `web/electron/main.cjs`; `scripts/phx-web` starts the site before opening it | Electron |

**So a change in `src/ui/hooks/`, `src/ui/input/` or `src/state/` changes the terminal and the web.** What each one
draws is separate: `src/view/`, `src/ui/overlays/` and `src/ui/chrome.ts` are only the terminal's, `web/src/components/`
only the web's. A change that must be seen in both is made twice in the drawing, once in the logic.

## The engine

- Next starts it on the first call and it outlives Next on purpose: restarting the site does not cut an answer. It ends
  after 30 minutes with no page open and nothing running.
- It holds the code it started with. After changing phx or `web/engine/`, type `/restart` in the web's chat.
- It listens on a socket file only this user can open, never on a network port. `PHX_WEB_SOCKET` picks another.
- It renders `useController` through Ink into nowhere. After each render `publish` sends every page only the parts that
  changed, at most 25 times a second. Text being streamed goes as an addition, not whole.
- Asks run one at a time. `settle()` waits for phx to render what the previous step changed; use it between two steps
  that depend on each other. Throw `Refused` for what the user should read; anything else becomes "phx could not do this".
- `{ do: "action" }` runs one of the terminal's click actions (`src/ui/input/actions.ts`), only those in `ACTIONS`.
- If the controller breaks, the engine logs it and exits. The log is `~/.local/state/phoenix-a/phx-web.log`.

**Two things that break it from the other side:**

1. It keeps the web's tabs in `web.json` by replacing the text `join(configDir, "config.json")` when it loads
   `src/lib/system.ts`. That line must stay as it is there, and `configDir` must stay exported.
2. It imports phx's functions by name, without types. Renaming one of them is not caught by `tsc`:
   `web/engine/server.test.ts` is what catches it.

## Who can call it

There is no login and the chat runs commands, so only a page of this server, on this computer, may call.

- The scripts listen on 127.0.0.1.
- Every method of every route starts with `const no = refuse(request); if (no) return no;`. A test fails for a route
  without it.
- Server actions (`web/src/app/actions.ts`) check `isLocal()`.

## Routes

| Route | Does | Reads from |
|---|---|---|
| `/api/phx/events` | the live state, as patches | engine |
| `/api/phx/ask` | what the page wants done | engine |
| `/api/phx/files`, `/api/phx/image` | files for the `@` menu; pictures of the chat | engine |
| `/api/conversations`, `/api/history`, `/api/agents` | saved conversations; today's requests and closed tickets; agents | engine, `fromEngine` |
| `/api/usage` | today's usage | phx's code, `fromPhx` |
| `/api/graph` | the maps of learning: `knowledge`, `memory`, `context` | the index, `~/.claude/projects`, `~/.local/share/phoenix-a/memory` |
| `/api/library/books`, `/api/library/search`, `/api/library/<slug>` | add and index books, search them, contents and pages | the index, phx's Python |
| `/api/architecture`, `/api/architecture/icon` | the drawing and the screens in `docs/` of the tab's folder; logos | that folder |
| `/api/voice` | hears and speaks | `voice/phx_voice.py`, kept running |

Three ways to reach phx, from the cheapest: `fromEngine` (the engine already has it), `fromPhx` in `web/src/lib/phx.ts`
(runs phx's modules in a new Bun process; never build its arguments from a request) and phx's Python. Do not write a
second version of a number the terminal also shows. The exceptions are `web/src/lib/format.ts` and `web/src/lib/team.ts`, since the
page cannot import phx's: tests keep both sides equal.

## Pages

`web/src/lib/pages.ts` lists them, and `top-bar.tsx` links to them.

| Address | What | Starts in |
|---|---|---|
| `/` | the chat | `web/src/components/shell.tsx` |
| `/learning` | study: what to do now, calendar, course, maps | `web/src/components/learning/panel.tsx` |
| `/learning?library`, `/learning?book=ddia&p=42` | the shelf and the reader; `/library` leads here | `web/src/components/library/views.tsx` |
| `/architecture` | the parts of the tab's project, each with its spec; `/product` leads here | `web/src/components/architecture/architecture.tsx` |
| `/studio`, `/studio?app` | the screen editor; with `?app`, on `docs/screens.json` of the tab's folder (or the older `telas.json`) | `web/src/components/studio/m3.tsx`, `web/src/components/studio/project-design.tsx` |

In the chat:

| On screen | File |
|---|---|
| the agents at work (block in the chat and bar above the message box) | `web/src/components/chat/team.tsx`; what it says in `web/src/lib/team.ts`; state in `src/state/team.ts` |
| messages, tool calls, diffs | `web/src/components/chat/blocks.tsx`, `markdown.tsx` |
| permission request | `web/src/components/chat/permission.tsx` |
| boxes (models, agents, tickets, flows, notes, reports) | `web/src/components/chat/overlay.tsx`, `agents-panel.tsx` |
| logs | `web/src/components/chat/logs-panel.tsx` |
| message box, `/` and `@` menus | `web/src/components/composer.tsx`, `web/src/lib/commands.ts` |
| sidebar, conversations | `web/src/components/sidebar.tsx`, `history.tsx` |
| status bar | `web/src/components/status-bar.tsx`, `pick-menu.tsx` |
| `Ctrl D`, `Ctrl H` | `usage-panel.tsx`, `history-panel.tsx` |
| voice mode | `web/src/components/voice/use-voice.ts`, `voice-panel.tsx` |

## How the pages work

- **Learning.** The plan comes from the Tutor's notes in the study folder (`web/src/lib/read-schedule.ts`,
  `web/src/lib/schedule.ts`); what the user marks goes to `agenda.md` there. The knowledge map joins the subjects of the books that
  mean the same (`web/scripts/knowledge_graph.py`), drawn by `web/src/components/learning/graph-view.ts`. In the current-context map the
  total is the API's and each part is an estimate.
- **Library.** Reads phx's index with `node:sqlite` and draws pages with `web/scripts/library.py`. Typing searches words;
  Enter searches by meaning, without the reranker (4 s instead of 20). Adding a book copies the PDF to `library/` and runs
  phx's indexer (`web/src/lib/add-books.ts`).
- **Architecture.** `docs/architecture.json` of the project is the drawing. The page saves it by itself (`use-drawing.ts`: undo, one save at
  a time, refused when the file changed on disk) and each save writes `docs/architecture.generated.md`, the text the agents read. phx
  tells every session of that folder about it (`src/lib/architecture.ts`), in the terminal too. The kinds of card, their fields, the questions
  left open and that text are pure functions in `web/src/lib/architecture.ts`: a new kind or field is only a line in `KINDS`. A request
  goes to the tab's agent, which follows `web/architecture/guide.md` and checks its work with `web/architecture/architecture.ts`; what it chose by itself
  is in `suggested`, until the user keeps or changes it. Logos are downloaded once into `~/.local/state/phoenix-a/logos`, never into the repository.
- **Studio.** `web/studio/` is the editor of Material 3 Expressive Screen UI (MIT), kept as our own code. After changing it,
  `cd web && bun run studio:build` puts it in `web/public/m3`, which the page shows in a frame.
- **Voice.** Whisper hears on this computer. Speaking uses Microsoft's online voice, so **the text read aloud leaves the
  computer**; Piper, local, is the fallback.

## Where it keeps things

| What | Where |
|---|---|
| tabs and open conversations of the web | `~/.config/phoenix-a/web.json` |
| effort, agent, filter, tickets, economy, details | the terminal's `config.json`, changed key by key |
| archived conversations | `~/.local/state/phoenix-a/archived.json`, web only |
| last page read of each book | the browser |

The web's own files use `~/.local/state/phoenix-a` even when `XDG_STATE_HOME` is set.

## Recipes

**Show something new from phx in the chat**
1. Add the field to `AppInfo` or `TabInfo` in `web/src/lib/engine.ts`.
2. Fill it in `appInfo()` or `tabInfo()` in `web/engine/server.ts`.
3. Draw it in the component. `applyPatch` needs no change.

**A new thing the page can ask**
1. Add it to `Ask`, with `tab` if it acts on the open tab: the engine then refuses it when another tab was opened meanwhile.
2. Handle it in `ask()` in the engine by calling phx's hooks. The rule itself goes in phx, not in the engine.
3. Test it in `web/engine/server.test.ts`.

**A new slash command.** Do it in phx (recipe in `docs/ARCHITECTURE.md`): it appears in the web by itself. Then, if it only
makes sense in the terminal, add it to `NOT_HERE`; if it has a page, to `COMMAND_PAGES`; if it needs nothing typed after
it, to `RUN_AT_ONCE`; if it opens an overlay, see below.

**A new box (overlay).** Add it to `Overlay` in the contract, to `overlayInfo()` in the engine and to `overlay.tsx`. One that
`overlayInfo()` does not know opens nothing in the web.

**A new route.** Start it with `refuse`. Keep reading in `web/src/lib/read-*.ts` (with `import "server-only"`) and rules without
input or output in a plain file, with a test beside it.

**A new page.** `web/src/app/<name>/page.tsx` with `PageFrame`, and a line in `PAGES`.

## Rules of the interface

- No visible scrollbars (`web/CLAUDE.md`).
- Text in Markdown is edited in the code editor (`web/src/components/chat/code-editor.tsx`), never in an input or a textarea.
  Short fields of an agent may be inputs.
- Icons come from `web/src/components/icons.tsx`, colours from `web/src/app/globals.css`.
- This Next differs from what models remember: read its guide in `web/node_modules/next/dist/docs/` first (`web/AGENTS.md`).

## Tests

`web/engine/server.test.ts` runs the real engine with a fake `claude`, through Next's own routes. The rules in
`web/src/lib/` have theirs beside them. `bun run test:window` clicks and types in the real window: see Tests in `docs/ARCHITECTURE.md`.
It compares only three screens: after changing another, look at it.
