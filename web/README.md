# phx-web

Phoenix A in a window or in the browser, on this computer. How it is made, and where to change it: `docs/WEB.md`.

```sh
bun install      # once, in this folder
phx-web          # opens it; phx-web foco, phx-web stop, phx-web log
bun run dev      # or by hand: http://localhost:3000
```

`phx-web` (`scripts/phx-web`) opens it in a window of its own, with the system's Electron (on Arch, the `electron43` package).
`PHX_WEB_ELECTRON` picks another one; without any it falls back to Chrome or the default browser. Links to elsewhere open in the
browser. Closing the window leaves the site on: `phx-web stop` turns it off. `phx-web foco` opens it in focus mode (bspwm).

- After an update of phx, type `/restart` in the chat. If something fails, look at `phx-web log` and `~/.local/state/phoenix-a/phx-web.log`.
- The web has its own tabs; effort, agent, filter, tickets, economy and details are shared with the terminal. Do not keep the same
  conversation open in both.
- The first tab is `$PHX_CWD`, by default the home folder. phx itself is found in `~/phoenix-a` or `$PHX_DIR`.

## Chat

`F1` lists the shortcuts. `Ctrl D` shows today's usage, `Ctrl H` today's requests and the closed tickets. Right click on a conversation
of the history to copy its `phx://conversation/<id>` link (in a message, it tells the model where to read it), archive it or move it to
the trash.

## Learning and books (`/learning`)

The study place: what to do now, the calendar, the course and three maps (the books, Claude Code's memories and what fills the current
context). Measuring the models stays in the terminal (`bun run bench`).

"Livros", or `/library` in the message box, is the book reader; `/library ddia 42` opens a page. The search is by words while typing, and
by meaning with Enter. "+ adicionar livro", or a PDF dropped on the shelf, adds and indexes a book. It needs Node 24+ and
`knowledge/setup.sh`. PDFs in the folder of `PHX_WEB_BOOKS` show on the shelf too, but the search does not cover them.

## Architecture (`/architecture`) and studio (`/studio`)

`/architecture` is where you design the backend of the tab's project. Describe it and the AI makes the first drawing, or start empty. Then
add parts (web app, API, worker, database, queue, cache, file storage, outside service), drag them, link them by the `+` on their side,
and choose for each one its language, architecture, routing, tests, scaling… plus a spec in your own words. "Runs in" says where: containers,
hosting and environments. What nobody decided is listed, and the agents must ask about it instead of assuming.

It is saved in the project, in `docs/architecture.json`, and every conversation of phx in that folder knows about it. "Send to chat"
leaves the request to build written in the chat box.

`/studio` is the editor of [Material 3 Expressive Screen UI](https://github.com/smartworldarafath/Material-3-Expressive-Screen-UI) (MIT, see
`studio/LICENSE` and `studio/NOTICE`). `/studio?app`, which a web app card opens, is on the screens of the project (`docs/screens.json`) and
saves every change; `/studio` alone keeps its own projects. Copying a prompt there enables "Send to chat" on the top bar.

## Voice

The microphone in the message box opens it: what you say goes out as a normal message and the answer is read back. Space speaks or sends,
Esc leaves. Each answer also has a button to hear it. Hearing runs on this computer; the text read aloud is sent to Microsoft's online
voice, with a local one as the fallback. Install once with `voice/setup.sh`, in phx's folder, then close and reopen the window so Electron
allows the microphone.
