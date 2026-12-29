<p align="center">
  <img src="docs/screenshots/mascote.gif" alt="Phoenix A mascot" width="200">
</p>

<h1 align="center">Phoenix A</h1>

<p align="center">
  <b>A terminal chat UI for Claude Code, made for day-to-day backend work.</b><br>
  Claude's edits, logs, stack traces and your code in one window, with the mouse working everywhere.<br>
  The default model is DeepClaude: plain Claude until 70% of your weekly plan, then Claude decides and reviews while DeepSeek does the cheap work.<br>
  Claude, Grok, paid DeepSeek and a free DeepSeek are one click away, per tab.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-d97757"></a>
  <img alt="Bun" src="https://img.shields.io/badge/runtime-bun-f3f4f6">
  <img alt="TypeScript" src="https://img.shields.io/badge/TypeScript-strict-7aa2f7">
  <img alt="Ink" src="https://img.shields.io/badge/UI-Ink-7fbf7f">
</p>

<p align="center">
  <sub>Unofficial community project, not affiliated with or endorsed by Anthropic.</sub>
</p>

<p align="center">
  <img src="docs/screenshots/08-boas-vindas.png" alt="Phoenix A welcome screen with Lume, the anglerfish mascot" width="900">
</p>

---

## Contents

- [Why](#why)
- [DeepClaude: orchestration, economy and autonomy](#deepclaude-orchestration-economy-and-autonomy)
- [Models](#models)
- [Quick start](#quick-start)
- [Features](#features)
- [Radar: fresh news through Grok (optional)](#radar-fresh-news-through-grok-optional)
- [Library: your books, searchable and readable (optional)](#library-your-books-searchable-and-readable-optional)
- [Keys and commands](#keys-and-commands)
- [Configuration](#configuration)
- [Another machine](#another-machine)
- [Upgrading from the Portuguese version](#upgrading-from-the-portuguese-version)
- [Troubleshooting](#troubleshooting)
- [How it works](#how-it-works)
- [Project structure](#project-structure)
- [License](#license)

## Why

Phoenix A drives the Claude Code CLI (`claude -p` with stream-json) and uses your existing Claude
Code login, tools, MCP servers and session history. There is no separate API key, and sessions move
freely between Phoenix A and Claude Code.

| | |
|---|---|
| ✎ **Edit inside the bubble** | fix Claude's code before or after it is applied, without copying it anywhere |
| ↶ **Undo a turn** | restore the files Claude changed, even without git |
| ▤ **Logs panel** | follow a container or command, click stack traces, send an error to Claude |
| ◆ **LGPD filter** | secrets and personal data are masked before anything is sent |
| ▦ **Rich answers** | tables, callouts, bar charts and progress bars rendered in the terminal |
| ▣ **Paste screenshots** | `ctrl+v` attaches an image, with a thumbnail in your bubble |
| ◔ **Economical by default** | Sonnet, low effort and short answers, with plan usage in the status bar |
| ◈ **Economy when you need it** | from 70% of the weekly plan Claude hands summaries, extraction and well-scoped code to DeepSeek; your folder only changes when you approve ([details](#deepclaude-orchestration-economy-and-autonomy)) |
| ⇄ **Any backend per tab** | Claude (Sonnet, Opus, Haiku), Grok, paid DeepSeek or the free DeepSeek pool, chosen per tab ([models](#models)) |

## DeepClaude: orchestration, economy and autonomy

Phoenix A runs on DeepClaude by default. It is an **economy mode that turns itself on**:

| Weekly Claude plan | DeepClaude behaves as | Status bar |
| --- | --- | --- |
| below 70% | plain Claude (Sonnet, or Opus per tab): no routing rule, no `deepseek` MCP | `claude ▾` |
| 70% or more | Claude decides, plans and reviews; DeepSeek does the cheap work | `deepclaude ▾ economy` |

The plan percentage is read when phx starts and every 5 minutes after that (Claude Code's `/usage`,
which costs nothing), so the switch happens on its own. A notice says when it turns on or off, and
open conversations switch on their next message, resuming the same session. When the week resets,
DeepClaude is plain Claude again.

In economy mode DeepSeek works through the `deepseek` MCP that phx starts itself, and phx appends
the routing rule to the system prompt, so the setup behaves the same on every machine.

```
you
 └─> Claude (Sonnet, or Opus per tab): decide, plan, review
      └─> routing
           ├─> free text tools: summarize_document, extract
           └─> paid delegate_code, in a copy of the repo
                └─> real test, exit code
                     └─> diff
                          └─> your approval (apply_delegation)
                               └─> apply to your folder
```

### How work is routed

| Work | Tool | Cost | Asks you? |
| --- | --- | --- | --- |
| Summaries, docs, classifications | `summarize_document` | Free (key A, 200/day) | No |
| Extraction and lists | `extract` | Free (key B, 200/day) | No |
| Well-scoped code changes | `delegate_code` | Paid | Yes |
| Applying a patch | `apply_delegation` | n/a | Yes |
| Architecture, business rules, security-sensitive work, commits | Stays with Claude | n/a | n/a |

- `delegate_code` works on a git worktree copy of the repo and returns a patch, the diff and the real
  exit code of the test run there. Your folder does not change.
- A patch whose test failed is never applied; `discard_delegation` drops it.
- Only `apply_delegation` changes your folder, and it asks first. Level `pro` is accepted only after
  2 `flash` failures in the same project.

### Economy

- `ctrl+d` opens a panel with today's usage, what routing saved and the delegation success rate.
- `/trace` lists the latest calls with model, tokens and cost.
- `/economy` prunes old tool outputs on the free model.
- `summarize_document` and `extract` are free (200 calls per day on each key; when one key runs
  out, the call moves to the other). `delegate_code` is paid credit, and the routing rule spends the
  free tools first.

### Autonomy and guard rails

- Runs without asking: `summarize_document`, `extract`, `discard_delegation`. They change nothing in
  your folder.
- Asks first: `delegate_code` (it costs money and sends code out) and `apply_delegation` (it changes
  your folder).
- `/work` marks a project as work. There `delegate_code` and `apply_delegation` are denied, because
  the executor sends code unmasked. `summarize_document` and `extract` still work, because they mask
  secrets and personal data before sending.
- Your own terms to mask (company names, internal domains, people) go in `/filter terms`,
  one regex per line.

<img src="docs/screenshots/10-uso.png" alt="ctrl+d: today's usage per backend, what routing saved and the free quotas" width="900">

## Models

`/model`, or a click on the model name in the status bar, opens the picker. The choice applies to
the current tab only, from the next message, so one tab can be on Claude and another on Grok.

<img src="docs/screenshots/09-modelos.png" alt="Model picker: Claude, Grok, DeepSeek and Free groups with cost and a detail card" width="900">

| Group | Models | Runs through | Cost |
| --- | --- | --- | --- |
| **Claude** | DeepClaude, DeepClaude Opus, Sonnet, Opus, Haiku | `claude -p` | Claude plan |
| **Grok** | Grok (grok-4.7), Grok Fast (grok-4.7-build-fast) | `grok agent stdio` (ACP) | Grok plan |
| **DeepSeek** | DeepSeek Pro (V4 Pro), DeepSeek Flash | `claude -p` pointed at the DeepSeek API | paid per token |
| **Free** | DeepSeek free (V4.1 Flash) | `claude -p` through a local proxy to SandBase | free, 400 requests a day |

- **Sonnet, Opus and Haiku** are plain Claude: never routed to DeepSeek, whatever the week is at.
- **Grok** uses your `grok` CLI login (`grok login --device-auth`) and its plan, not Claude's.
  Phoenix A's effort setting is passed on, so Grok does not reason at its default `high`. Claude and
  Grok cannot resume each other's conversations: switching a tab between them starts a new one (the
  history stays on screen), and asides are Claude-only.
- **Free** pools two SandBase keys: key A serves the first 200 requests of the UTC day, then key B
  takes over in the middle of the conversation (`free N/400` in the status bar). A key refused with
  429 is retried once on the other one. With only key A saved, the cap is 200.
- **Long conversations:** Claude and DeepSeek keep the whole session; Claude Code compacts it itself
  near the real context limit. Only the free model (no prompt cache, every token resent) starts a
  new session at ~40k tokens, carrying a short brief of the goal.

## Quick start

**Requirements**

| | |
|---|---|
| [bun](https://bun.sh) | runtime |
| `claude` CLI | logged in and on your `PATH` |
| Truecolor terminal | Alacritty, kitty, WezTerm, Windows Terminal… |
| [Nerd Font](https://www.nerdfonts.com) | for the icons (the regular variant, not *Mono*); without one, set `CTUI_PLAIN_ICONS=1` |

**Install**

```sh
git clone https://github.com/RobertoBarbosa-AurTTY/phx phoenix-a   # keep the folder name: phx looks for itself in ~/phoenix-a
cd phoenix-a
bun install
bun run src/main.tsx [directory]
```

**Optional: a `phx` command**

```sh
printf '#!/bin/sh\nexec bun --config="%s/mcp/bunfig.toml" run "%s/src/main.tsx" "$@"\n' "$PWD" "$PWD" > ~/.local/bin/phx
chmod +x ~/.local/bin/phx
```

`--config` matters: without it, Bun runs the `preload` of a `bunfig.toml` in the folder where you open phx.

**Optional: phx in the browser**

`web/` is the same engine with a browser interface. Both are meant to have the same features:

```sh
(cd web && bun install)
ln -s "$PWD/scripts/phx-web" ~/.local/bin/phx-web
phx-web          # opens it; phx-web stop turns it off, phx-web log follows the log
```

It needs Linux with systemd. See [web/README.md](web/README.md).

<details>
<summary><b>Optional tools (Linux)</b></summary>

| Tool | Used for |
|------|----------|
| `wl-clipboard` (`wl-paste`) | clipboard access on Wayland |
| `xclip` | clipboard access on X11 |
| `imagemagick` (`magick`) | image thumbnails |
| `notify-send`, `xdotool` | notifications and the window urgency hint |
| `gio` | moving deleted conversations to the trash |
| `docker` | container logs |

</details>

## Features

### Edit Claude's code inside the bubble

Every code change Claude proposes or makes can be corrected in place.

- **Before it applies:** press `e` on the permission prompt, or click `✎ edit before applying`.
  `ctrl+s` saves and allows, and Claude is told about your version.
- **After it applied:** expand the actions and click `✎ edit` on the diff. Saving rewrites that
  part of the file, and only if it did not change since.
- **Code blocks in answers:** click `✎ edit`. The block is marked "edited by you", and your
  version goes to Claude with your next message.

The editor has line numbers, syntax highlighting and auto-indent; `tab` indents and a click places
the cursor.

### Undo a turn

Files are snapshotted around each `Edit`/`Write`. `↶ undo` on a Claude turn restores them,
newest first, and Claude is told the files went back.

- A file that changed again since the edit is left alone, and you are told.
- Changes made through `Bash` are not covered.

### Custom agents

Pick how Claude works with you: click the `◎ default ▾` button in the status bar, press `ctrl+g` or
type `/agents`. Three agents come ready, and you can add your own:

<img src="docs/screenshots/11-agentes.png" alt="Agent picker with effort, scope and a detail card" width="900">

| Agent | Behaviour |
|---|---|
| **Focus** | does exactly what was asked, one task at a time, one-line summary at the end |
| **Analytical** | investigates first: symptom, hypotheses, evidence, root cause and trade-offs; no edits without your OK |
| **Tutor** | explains the why and gives hints instead of the answer; you write the code |

Each agent is a Markdown file in `~/.config/phoenix-a/agents/`. A project can add or override
agents in `.phoenix-a/agents/`. Its body is appended to Claude Code's system prompt, and the
optional frontmatter sets the model and effort:

```markdown
---
name: Reviewer
description: reviews the diff like a senior
model: opus      # optional
effort: high     # optional
---
You are in REVIEWER mode. …
```

In the list, `e` opens the selected agent's `.md` in the built-in editor (`ctrl+s` saves) and `n`
creates a new one. A change applies from the next message, and the conversation is kept.
`/agents focus` switches directly, and `/agents default` goes back to the default concise style.

### Memory

phx keeps its own memory, per project, in `~/.local/share/phoenix-a/memory` (`CTUI_MEMORY` changes it). After each
answer it notes what was asked, what was answered and which files changed; the agent keeps `estado.md`, where the work
stopped. A new conversation starts with both. Only what happens inside phx goes in, and Claude Code's auto memory is
off in phx's sessions. phx also keeps its own copy of each conversation, which the history lists, searches and
reopens, even after Claude Code or Grok removed theirs. Secrets are masked before writing. It does not sync between computers yet, and Grok
conversations are recorded but do not receive it yet.

### Demand tickets

Claude keeps one note per **demand** in phx's data folder (`~/.local/share/phoenix-a/tickets`), holding only the
scope and the solution, and saves every ticket in the **tickets table of the sync database** (the note is the
offline copy):

```markdown
---
id: 12
uid: 0b9a…              # stable id in the database
status: done            # open | done | cancelled
project: orders-api
created: 2026-12-11T14:02
updated: 2026-12-11T14:40
delivered: 2026-12-11T14:40  # stamped when it becomes done
duration_min: 38
tags: [ticket]
---
# Token expires too early

**Scope:** the JWT expires after 5 min; it should last 1h.

**Solution:** expiresIn 1h in src/auth.ts:42.
```

Phoenix A starts a small MCP server (`src/mcp/tickets.ts`) with every session, and its tools
are allowed without a prompt. When you ask for a concrete piece of work, Claude checks the open
tickets, opens one if none covers it, and marks it `done` with the solution in one sentence
when it is done (or `cancelled` with the reason). Questions and chit-chat get no ticket, and Claude
is told not to write other notes about the demand.

The sidebar lists the project's open tickets and, right below **new conversation**, the recent
history (done and cancelled; click one to open it in the panel). Click an open ticket
or type `/tickets` to open the panel:
`d` marks it done, `c` cancels, `r` reopens (each asks for an optional one-line solution or reason),
`⏎` opens the note in the built-in editor, `n` opens a ticket yourself and `tab` switches between
**open** and **history** (the whole history of done and cancelled tickets, newest first;
nothing is pruned). Claude is told about the changes you make.
The top of the panel shows your **delivery time** for the project: the average and the median
from opening to `done`, so you can see how long a demand takes you. It is wall-clock time,
so a ticket left open overnight counts the night; the median keeps one of those from skewing it. `/tickets off` turns the feature off.
Set `CTUI_TICKETS` to use another folder. With `/sync` configured, every open/status change also goes straight to
the Neon `tickets` table; the next sync brings the other machines' tickets down as notes (a hand edit is kept).
phx needs no other app for its data: tickets, study (`study`), notes (`notes`) and memory live in that data folder.
Whoever had them in an Obsidian vault gets a copy there on the first run; the vault is left untouched.

### Flows: rules and flows for every agent

Define once how work must be done, and every agent follows it. Each item is a Markdown file in
`~/.config/phoenix-a/flows/` (or `.phoenix-a/flows/` in a project, which wins
over a global file with the same name). `when` says when it applies:

| `when` | What happens |
|---|---|
| `always` | a **rule**: the text goes into the system prompt of every agent |
| `ticket-done`, `ticket-opened`, `ticket-cancelled` | a **flow** that runs after that ticket event |
| `manual` | a flow you run from the list or with `/flows <name>` |

A flow is a list of steps. A step starting with `$` is a command Phoenix A runs itself, and the
flow stops at the first one that fails. Any other step is an instruction Claude carries out:

```markdown
---
name: Delivery
description: tests, commit and push when a demand is done
when: ticket-done
---
- $ bun test
- Commit this demand's changes as Conventional Commits, citing the ticket.
- $ git push
```

When the event happens, a card appears in the chat with the steps and `▶ run` / `skip`;
nothing runs until you confirm. The card shows each step as it runs. If a command fails, the
output goes to Claude to fix the cause, and `↻ run again from the failed step` continues from the step that failed.
Consecutive instructions go to Claude as one turn. Claude is told which flows exist, so it does
not run their steps on its own when it finishes a ticket.

`/flows` (or `ctrl+k` → Flows) lists them: `⏎` runs a flow now, `e` edits the
`.md` in the built-in editor and `n` creates one. An example `delivery.md` comes with
`when: manual`; switch it to `ticket-done` to turn it on.

### Logs panel and clickable stack traces

`/logs <container>` follows `docker logs -f`; `/logs <command>` follows any command, such as
`/logs tail -f app.log`. The panel opens under the chat.

- Errors and warnings are coloured, and `errors only` filters to them.
- **Investigate** sends the selected error (or the last one) with its stack trace and the files it
  names, asking Claude for the root cause rather than the symptom.
- Code locations such as `src/services/orders.ts:10:18` become links in logs, tool output and
  answers. A click previews the code, and `@` mentions it in your message.

### Secrets and personal data filter (LGPD)

On by default; `/filter` turns it off.

- Everything you send is masked first: tokens, JWTs, API keys, private keys, cookies, passwords in URLs and
  `key=value` pairs (`DB_PASSWORD=…` too), values from the project's `.env` files, CPF and CNPJ (with
  or without dots), e-mail and phone numbers. It goes by format: a password alone in a sentence can
  pass, so use `/secret`.
- **Names of your own** (company, clients, servers, domains): `/filter terms` opens the list, one per line. They become
  `‹INTERNAL›`, except inside the path of a file that exists, which the model needs. Private addresses (`10.…`, `192.168.…`)
  become `‹IP›`. The list stays on this computer (`~/.config/phoenix-a/mask.txt`), so fill it on each one.
- What the model reads by itself, in files and command output, is not filtered.
- Claude Code is started with `Read(.env*)` denied, so Claude does not read secrets files.
- A notice shows how many items were masked.
- **Secrets Claude needs to use:** `/secret NAME` opens a popup with masked input. The value goes
  only into the environment of the `claude` process, in memory and never on disk, and Claude is told
  to use `$NAME` without printing it. If the value later shows up in a message, it is masked as
  `‹SECRET:NAME›`. Output of commands Claude runs is not filtered, so `echo $NAME` would still
  reveal it. The value is gone when the app closes.

### Rich answers and screenshots

Claude is told the UI renders these, and uses them when they help: bordered tables, callouts
(`> [!NOTE]`, `> [!WARNING]`…), bar charts (a ```` ```chart ```` block of `Label: number` lines) and
progress bars (a ```` ```progress ```` block of `Label: 45%` or `Label: 3/10` lines). Claude Code's
`/usage` report is drawn as cards with bars.

`ctrl+v` with an image in the clipboard attaches it, with a thumbnail in your bubble. Large images
are re-encoded to stay under the API limit; `⌫` in an empty input or `✕` removes an attachment.

### Layout and everything else

- **Welcome screen** with Lume, the anglerfish mascot: its lure glows, its eye blinks and its tail
  fin beats while the chat is empty; the timer stops as soon as the conversation starts. A tip of
  the day rotates under the shortcuts.
- **Tabs per project directory**, restored on the next start: `alt+1…9`, `/tab <dir>`, or the `+`
  in the header; the `✕` next to a tab (or `/close`) closes it.
- **Sidebar** with "new conversation", the project's conversation history (click to reopen one;
  the trash icon moves it to the trash after a confirmation), open tickets, the context meter with
  files and MCP servers, and Claude's task list; `^b` shows or hides it.
- **Bubbles:** yours on the right, Claude's on the left, with times. Code blocks and commands
  (Bash calls and `!` shell lines) have a copy button; for any other text, drag to select. Tool calls
  fold into one line (`▸ 4 actions · Read ×3 · Edit ✓ 41s`); the diff of a pending edit always shows.
- **Mouse everywhere:** wheel scrolling, tabs, conversations, tool calls, permission keys,
  suggestions, palette items, buttons, the status bar and log lines.
- **Select to copy:** drag over the chat to highlight text; releasing the button copies it.
  It works while Claude is answering, and bubble borders are left out.
- **Status bar:** while an answer runs, the mode pill shows a spinner and the elapsed time. Context
  (`12k/200k`) and token counters update on every API call, so they move during long agent turns.
  Plan usage (session and week, with the time to each reset) is read at startup and every 5 minutes,
  and also updates from Claude Code's rate-limit events; click it for the full `/usage`. The model
  name shows `economy` when DeepClaude is routing to DeepSeek.
- **Today's history (`ctrl+h`):** every request of the day with model, tab, tokens and duration,
  plus a tickets tab.

<img src="docs/screenshots/12-historico.png" alt="ctrl+h: today's requests per backend" width="900">

- **History pruning (`/economy`, on by default):** SandBase free has no prompt cache, so each turn
  resends the conversation. Tool outputs older than the last two turns become a one-line note when
  they are longer than 2000 characters. Paid DeepSeek also goes through the local proxy, in
  `auto` mode: usage/cost is tracked in real time (one JSON line per model call — tokens, cache
  hit, USD — in `~/.local/state/phoenix-a/proxy.jsonl`), and pruning only starts after a call that
  found the prompt cache cold (`cache_read_input_tokens` 0), so a warm cache is never broken.
  Claude does not use the proxy.
  - `GET /_proxy/cost` returns the running totals (calls, tokens, cache-hit %, USD, per model, last calls).
  - `GET /_proxy/mode` reads and `POST /_proxy/mode` with `{"mode":"monitor"}`, `{"mode":"auto"}`
    or `{"mode":"prune"}` switches pruning at runtime. In `auto` the reply also carries
    `pruning`, whether the next prompt will be cut. The port is the local one Phoenix A gave to Claude
    (`ANTHROPIC_BASE_URL`); the proxy only listens on 127.0.0.1.
- **Free daily cap:** on SandBase free the status bar shows `free N/400` for the UTC day (`N/200`
  with only key A; resets at 21:00 in Brasília). At the cap the next message is refused. A free agent
  cannot spawn a subagent.
  With `/sync` configured, this count also lives in the Neon `free_usage` table (one row per day and
  machine), so it survives a reinstall and the bar counts every computer's requests together.
- **Notifications** when Claude finishes or asks for permission while the window is unfocused or
  the tab is in the background: `notify-send`, the X urgency hint (shown by tiling WMs such as
  bspwm) and a `●` on the tab.
- **Input:** multi-line with `shift+enter`, history, `@file` and `/command` completion (`/us` +
  Enter runs `/usage`), `!command` to attach a shell command's output.
- **Sending while Claude works:** the message waits in a queue, greyed out at the end of the chat, and Claude takes it in
  as extra context at its next step (asides and `/commands` wait for the answer to end). A queued message can be taken
  back to the input or dropped. **Stop** (`esc`, or the stop button) stops at once and holds the queue until you press
  "send now" or send something else. With agents running, stop also ends them at once (also after the answer), by closing the
  Claude process; the next message resumes the conversation.
- **Editing a sent message:** select it and press `e` (web: the pencil on it). Sending replaces it and everything after
  it in the conversation; files that were changed stay changed.
- **Agents at work**: when Claude starts agents, a block in the chat shows what each one is doing, its actions, time and report
  (click to open it), and a line above the input stays while any is running. After 90 s with no new action it turns yellow.
- **Agent and chat modes** (`shift+tab`); chat mode disables tools.
- **Themes** (`ctrl+t`): onyx, tokyo, gruvbox. The terminal background follows the theme while the
  app runs (OSC 11) and is restored on exit.

## Radar: fresh news through Grok (optional)

When the [Grok CLI](https://x.ai) is installed and logged in, every Claude session gets the `radar`
MCP server (`src/mcp/radar.ts`). Claude stays the engine; its `radar_search` tool asks Grok what is
new on X and the web about a topic (`topic`, `days` 1–30, optional `focus`) and gets dated, linked
items plus takeaways. Grok runs headless, read-only (plan mode), without memory, in an empty temp
folder; the topic goes through the same redaction as the chat.

- Results are **unverified leads**, and say so: check the link or the official docs before using them.
- Each call asks for permission (the tool is not auto-allowed) and counts against a daily cap
  (10 by default, `CTUI_RADAR_LIMIT`; counter in `~/.local/state/phoenix-a/radar.json`).
- About a minute per call. Without the Grok CLI the server is simply not started.

## Library: your books, searchable and readable (optional)

Put PDFs in `library/` and run `knowledge/setup.sh` once per machine (Python 3.11+; it downloads
~3 GB of models and indexes the books). From then on every Claude session has the `library` tools:
the agents search your books only when you ask them to (the Tutor also opens the pages of your study plan),
ground the advice in them and cite the pages as `library:<book>#p<page>`. Those citations are links:
click one, or type `/library` (`/library ddia 42`), to read the page in phx itself, full screen:
two pages side by side when the terminal is wide enough (`←` `→` turn pages, `↑` `↓` read on:
they scroll, then turn the page; the wheel scrolls, `m` mentions the pages in the chat, `esc` goes back to it). The search is hybrid and multilingual
(questions in Portuguese find English books); how it works and its eval are in
[knowledge/README.md](knowledge/README.md).

## Keys and commands

<details open>
<summary><b>Keys</b></summary>

| Key | Action |
|-----|--------|
| `⏎` / `⇧⏎` | send / new line |
| `esc` | cancel the answer, close a panel or overlay |
| `tab` | cycle focus: input → sidebar → chat → logs |
| `⇧tab` | agent / chat mode |
| `y` `Y` `n` `e` | permission: allow, always this session (never for git pushes, deletes, databases, deploys, installs or paid models), deny, edit inside the bubble |
| `ctrl+s` | save the inline code editor |
| `ctrl+v`, `ctrl+shift+v` or `alt+v` | paste an image (or text) from the clipboard (`alt+v` when Windows Terminal swallows `ctrl+v`) |
| `ctrl+l` | open or focus the logs panel |
| `ctrl+k` | command palette |
| `ctrl+g` | agents: choose, edit or create |
| `ctrl+n` | new conversation |
| `ctrl+b` | show or hide the sidebar |
| `ctrl+t` | change theme |
| `ctrl+d` | today's usage, savings and free quotas |
| `ctrl+h` | today's history: requests and tickets |
| `ctrl+r` | update from git (fast-forward), install its dependencies, check it builds, and restart |
| `alt+1…9` | switch tab |
| `pgup` / `pgdn` | scroll the chat |
| `r` (chat focused) | reply to the selected message, WhatsApp-style |
| `F1` | help |
| `ctrl+q` | quit |

**In the chat:** `↑↓` move across messages and tools, `⏎` opens a tool or replies to a message, `r` replies.
**In the sidebar:** `↑↓` move, `/` search, `d` delete.
**In the logs panel:** `↑↓` select, `⏎` investigate, `e` errors only, `c` clear, `x` close.

</details>

<details open>
<summary><b>Commands</b></summary>

| Command | What it does |
|---------|--------------|
| `/new` | new conversation |
| `/logs <container or command>` | open the logs panel |
| `/filter [on\|off]`, `/filter terms` | secrets and personal data filter; `terms` edits the names of your own to hide |
| `/work [on\|off]` | marks this project as work: the orchestrator cannot send its code to DeepSeek (`delegate_code` off) |
| `/secret <NAME>` | type a password or token in a popup; Claude gets only `$NAME` |
| `/flows [name]` | rules and flows for every agent; with a name, runs that flow |
| `/tickets [all\|on\|off]` | demand tickets panel (open, or the full history with `all`), or turn tickets on or off |
| `/economy [on\|off]` | prune old tool outputs on the free model; Claude and paid DeepSeek stay intact |
| `/agents [name]` | choose an agent, or open the list to edit their `.md` |
| `/model [name]` | model picker, or set this tab's model (`sonnet`, `grok`, `free`, …) |
| `/deepclaude pro`, `/deepclaude flash` | DeepClaude on this tab |
| `/effort low\|medium\|high` | reasoning effort |
| `/details` | show or fold tool steps |
| `/chat`, `/agent` | mode |
| `/tab <dir>`, `/close` | open or close a tab |
| `/theme`, `/sidebar`, `/help`, `/quit` | theme, sidebar, help, quit |

Claude Code's own commands (`/usage`, `/context`, `/compact`, `/review`, …) pass through.

</details>

## Configuration

Settings persist in `~/.config/phoenix-a/config.json` (`$XDG_CONFIG_HOME` is respected): theme,
sidebar, open tabs, model, effort, filter, history pruning, last plan usage and the known slash commands.

| Variable | Effect |
|----------|--------|
| `CTUI_TICKETS=/path` | folder for demand tickets (default `~/.local/share/phoenix-a/tickets`) |
| `CTUI_PLAIN_ICONS=1` | plain Unicode icons instead of Nerd Font glyphs |
| `CTUI_NO_KITTY=1` | do not enable the kitty keyboard protocol |
| `CTUI_DEBUG=/path/file.log` | log key, focus and notification events |
| `CTUI_INCR=1` | Ink incremental rendering (off by default: with the kitty protocol it garbles the first row in some terminals) |

## Another machine

The code travels through git; the application's own `/sync` (Neon) does **not** carry code —
it syncs `config.json` globals, `agents/`, `flows/`, the Tutor's study folder, the `tickets` table
and the usage history.

```sh
git clone https://github.com/RobertoBarbosa-AurTTY/phx phoenix-a   # first time
git pull                                                      # later
bun install
bun run check   # every test and type check; also runs before each git push
```

No books come with phx: put your own PDFs in `library/` and run `knowledge/setup.sh`. Git ignores
them and their index (`library/index.sqlite.gz`), so they are not published by mistake; in a private
copy, `git add -f` carries them to another machine, where `knowledge/setup.sh` restores the index
instead of indexing again (it still downloads the ~3 GB of models the search runs on).

Per-machine, not in the repository:

| Kept local | How to set it up |
|------------|------------------|
| `~/.config/phoenix-a/deepseek.key` | `/deepseek` (the key is validated on save) |
| `~/.config/phoenix-a/sandbase.key` | `/sandbase` (free key A) |
| `~/.config/phoenix-a/sandbase-b.key` | free key B, also used by the `deepseek` MCP: `read -rsp 'key B: ' K && printf '%s\n' "$K" > ~/.config/phoenix-a/sandbase-b.key && chmod 600 ~/.config/phoenix-a/sandbase-b.key && unset K` |
| Grok login | `grok login --device-auth` (only for the Grok models) |
| `~/.config/phoenix-a/neon.url` | `/sync` (connection URL for the shared database) |
| `~/.config/phoenix-a/config.json` | written by the app; global settings merge through `/sync` |

## Upgrading from the Portuguese version

Earlier versions of Phoenix A had a Portuguese interface and stored data under Portuguese names.
The data moves to the English names on its own (`src/lib/migrate.ts`); there are no aliases for the
old commands or names.

- **On the first start**, local data migrates: the `agentes/` and `orquestracao/` folders become
  `agents/` and `flows/` (also a project's `.phoenix-a/` folders, when the project is opened), the
  untouched starter agents are replaced by the English ones, flow frontmatter (`quando:` → `when:`,
  `maquinas:` → `machines:`), ticket notes (`pendente`/`finalizado`/`cancelado` →
  `open`/`done`/`cancelled`, plus their frontmatter keys and labels), `config.json`, the per-machine
  state files, and the DeepSeek and triage MCP caches (`~/.cache/triagem` → `~/.cache/triage`,
  `~/.config/triagem` → `~/.config/triage`, with `mascarar.txt` → `mask.txt` and the variable
  names inside its `env` file).
- **On the first `/sync`**, the shared database migrates the same way, once.
- **Update every machine.** Once one machine has migrated the shared data, older versions no longer
  understand it.
- **Environment variables** you set yourself in your shell profile must be renamed by hand:
  `PHX_NOTAS_DIR` → `PHX_NOTES_DIR`, `DEEPSEEK_MCP_MODELO` → `DEEPSEEK_MCP_MODEL`,
  `DEEPSEEK_MCP_PRO_LIVRE` → `DEEPSEEK_MCP_PRO_FREE`.
- **Triage MCP:** it was removed. If you registered it: `claude mcp remove -s user triage` (or `triagem`).

## Troubleshooting

| Symptom | Fix |
|---------|-----|
| Panels and bubbles are navy blue | the terminal does not announce truecolor, so the theme falls back to 256 colours. Windows Terminal supports it but does not set the variable: `export COLORTERM=truecolor` (for example in the wrapper or your shell profile) |
| Icons are tiny or squeezed | use the regular Nerd Font variant (e.g. `JetBrainsMono Nerd Font`), not the *Mono* one (`JetBrainsMono NF`), which shrinks each icon to one cell |
| A strip on the right is not filled | that is the terminal's padding and scrollbar; in Windows Terminal set `"padding": "0"` and `"scrollbarState": "hidden"` on the profile |
| Many `bun … phoenix-a` processes, high memory | versions before the supervisor started each `ctrl+r` restart inside the old process, which stayed alive (~200 MB each). Quit with `ctrl+q` once (they close in a chain) and update: now `src/main.tsx` is a small supervisor and every restart replaces the app |
| Pasting an image does nothing | install `wl-clipboard` on Wayland or `xclip` on X11, copy the image in another app, then use `ctrl+v`, `ctrl+shift+v` or `alt+v` in Phoenix A. In Windows Terminal, `ctrl+v` is bound to the terminal's own paste and is not sent when the clipboard holds only an image: use `alt+v`. `ctrl+c` interrupts the current answer, clears a non-empty input, or exits when the input is empty |

## How it works

Phoenix A starts one `claude -p --input-format stream-json --output-format stream-json
--permission-prompt-tool stdio` process per tab, resuming the stored session. A Grok tab runs
`grok agent stdio` instead and talks to it over the Agent Client Protocol (`providers/acp.ts`);
its tool calls are mapped to Claude Code's names so diffs, undo and permissions work the same.

`src/main.tsx` is a small supervisor that runs the app (`src/app.tsx`) as a child process. `ctrl+r`
makes the app exit with status 75 and the supervisor starts a fresh one, so the old process and its
memory really go away.

- **Events:** it renders the streamed events and answers `can_use_tool` permission requests itself.
  That is how the in-bubble editor can change an edit before it runs, through `updatedInput`.
- **History:** conversations are read from `~/.claude/projects/<dir>/<session>.jsonl`, the same
  files Claude Code uses.
- **Rendering:** every frame is laid out into styled rows in plain TypeScript, then drawn by Ink.
  Clickable parts carry an action id, and SGR mouse reports are mapped onto them.

## Project structure

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how the pieces fit together and recipes for
adding commands, overlays and backends.

```
src/
├── main.tsx              entry point: supervisor that (re)starts app.tsx
├── app.tsx               the app: config, initial state, render
├── claude/
│   ├── session.ts        spawns `claude -p`, parses stream-json, answers permission requests
│   ├── history.ts        lists and loads stored Claude Code sessions
│   ├── diff.ts           builds the diff shown for Edit/Write before they run
│   └── edits.ts          edit-tool helpers: snapshots, undo, the editable field of a tool call
├── providers/            model backends: DeepSeek, SandBase free model (keys A+B), Grok over ACP, DeepClaude economy, model picker list
├── proxy/                local proxy in front of SandBase and paid DeepSeek; prunes old tool outputs, tracks cost and cache hit
├── state/                app state and reducer
├── text/                 styled segments, wrapping, Markdown, highlighting, charts, tables
├── view/                 chat bubbles, inline code editor, logs panel, mascot, selection → rows
├── lib/                  terminal and mouse, clipboard, images, notifications, logs, masking,
│                         agents, flows, tickets, config, history pruning, sync,
│                         migration from the Portuguese layout (migrate.ts)
└── ui/
    ├── App.tsx           composition root: controller + screen + keyboard + mouse
    ├── app/              controller (wires the hooks), screen layout, hit map, keys, types
    ├── hooks/            one hook per feature: sessions, flows, tickets, agents, logs,
    │                     code editor, file editor, workspace (tabs/conversations/settings)
    ├── input/            keyboard and mouse routing, slash commands, palette, completion
    ├── overlays/         pure renderers for modal boxes (palette, agents, tickets, flows…)
    └── chrome.ts …       header, status bar, input box, sidebar, icons, line editor
web/                      optional browser interface (Next.js), opened with `phx-web`
mcp/
├── deepseek.ts           the DeepSeek MCP server that DeepClaude delegates to
└── mask.ts               masks what the MCP sends out
docs/
├── PRD.md                why phx exists, for whom, and what it is not (in Portuguese)
├── DECISIONS.md          why it is made this way (in Portuguese)
├── ARCHITECTURE.md       layers, data flow, state, input routing, recipes
├── WEB.md                the browser version: engine, contract, routes, pages, recipes
├── LEARNING.md           the /learning panel and how it measures
└── screenshots/          the images in this README
```

## License

[MIT](LICENSE)
