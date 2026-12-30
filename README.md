# phx (Phoenix A)

A powerful platform for vibe coding: from the idea to code that is built, tested and audited, with you deciding and the
AI building. In a window (`phx-desktop`, Tauri) and in the terminal (`phx`), over one engine in Rust.

- **Architecture.** Draw the parts of the project and how they connect, choose the technologies, and write the PRD, the
  SPEC and the rules (`CLAUDE.md`) of the whole and of each part. The agents read it all before they write code.
- **Studio.** Design the screens; the agent builds them as they were drawn.
- **Agents.** Claude Code and other models work in your folder, in tabs, with permissions, tickets and undo.
- **Memory and library.** What the agents remember, and your books, at hand for them and for you.
- **Same engine, two faces.** The terminal and the window draw the same state from `crates/engine`; a feature
  that makes sense in both works in both.
- **Security built in.** A read-only **audit** of a folder (`phx audit`) and a live **attacker** of a running
  target (`phx attack`), each with the exact command or request that proves a finding. See [Security](#security).
- **Local and private.** The window opens no TCP port but the model proxy on `127.0.0.1`; what the user sends
  is masked first; what spends money, sends code out or changes files asks first.

## Build

Needs a recent stable Rust (`rust-toolchain.toml` pins it), Node, and — for the books and the voice — Python.

```sh
scripts/check        # every check, side by side: types, tests, the terminal and the window end to end
scripts/release      # both binaries + the window's page, and the tar.gz /update downloads
```

`cargo run -p phx` starts the terminal; `cargo run -p phx-desktop` the window (it builds the UI first).

## Install (Arch Linux)

```sh
cd packaging && makepkg -si     # installs phx and phx-desktop, the .desktop launcher and the icon
```

Or drop the two binaries from `scripts/release` into `~/.local/bin`. A phx installed by a package is the
package's to update; a phx in `~/.local/bin` updates itself.

Once an hour phx asks GitHub whether a newer release is out. When there is one, the status bar offers it: one click (or
`/update`) downloads it, checks it and starts phx again. `PHX_NO_UPDATE_CHECK=1` turns the look off.

## Optional parts

```sh
phx setup books      # the knowledge engine: a local, offline search over your library
phx setup voice      # offline speech: Piper (speak) and Whisper (listen)
```

## Security

Two layers, both of which the agent and the CLI run the same way, and neither of which calls a model.

- **Layer 1 — audit (reads the code).** `phx audit <folder>` runs gitleaks, osv-scanner and semgrep over a
  folder and groups the findings into subjects, sorted by what to do first, each carrying the exact command
  that found it. Secrets are masked; "no findings" is not a clean bill of health. The whole disk and the home
  folder are refused, so a scan never wanders off the project. `--json` / `--ndjson` stream the events.
- **Layer 2 — attacker (hits a running target).** `phx attack <url>` maps the site with a same-origin spider,
  then attacks every parameter it finds (XSS, SQLi, SSTI, SSRF, XXE, open redirect, upload, IDOR/BOLA, CSRF,
  command injection) plus site-wide checks (headers, exposed files, port recon). Each result keeps the
  request and response as replayable proof, and a `vulnerable` verdict is re-run to verify. **The scope is
  locked by the network:** a loopback target is your own copy and every attack runs; any other host needs
  `--authorized` (you confirm written authorization) and a write/rce attack needs `--destructive` on top. An
  unauthorized host gets nothing sent to it.

Both are in the window's **Security** tab (Audit / Attack) and the terminal's `secaudit` agent.

## Layout

See `AGENTS.md` for the crate map and the rules. In short: `crates/{base,domain,usage,models,security,
pages,engine}` hold the engine; `apps/{cli,desktop}` only draw and forward; `ui/` is the window's page.

## License

MIT. Nothing of a company, of people, or under someone else's copyright is in this repository.
