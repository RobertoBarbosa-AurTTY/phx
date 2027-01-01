# Working on phx

phx is a chat for Claude Code and other models, in a window (`phx-desktop`, Tauri) and in the terminal (`phx`), over one
engine in Rust. It is the Rust version of `phoenix-a` (TypeScript) and reads and writes **the same files, in the same formats**.

## Map

| Where | What | May depend on |
|---|---|---|
| `crates/base` | folders, files, dates, child processes | nothing of phx |
| `crates/domain` | the rules: masking, permission, tickets, agents, flows, memory, saved conversations | base |
| `crates/usage` | what was spent: usage, trace, dashboard, delegations | base, domain, models |
| `crates/models` | the backends (DeepSeek, SandBase, Grok), the local proxy, delegated work, radar | base, domain |
| `crates/codegraph` | the graph of a project of TypeScript, JavaScript, Python, Rust or Go: files, symbols, imports, calls, cycles, what a change reaches | base |
| `crates/trust` | CodeTrust: what changed since the last commit, checked by the tools of the project (types and tests of TypeScript, JavaScript and Rust; any other language ends as not verified), and the verdict; at the end of a work, also the plan of the agent and the review | base, domain |
| `crates/pages` | what the pages of the window read: books, maps, architecture, memories, voice | base, domain |
| `crates/engine` | the state of the chat and what changes it; the contract with the screens; the MCP servers (`src/mcp`) | all above |
| `apps/cli`, `apps/desktop` | terminal and window: they only draw and forward | all |
| `ui` | the page of the window (React, Vite) | the contract |
| `studio` | the screen editor (Next.js, vendored), built into `ui/public/m3` | nothing of phx |
| `python` | book search and voice, carried inside the programs | nothing of phx |

Linux; the window also builds and runs on Windows, so keep the `cfg(windows)` and `cfg(not(unix))` parts. The `claude` CLI is the main backend; the terminal does not start without it.

## Commands

| To | Run |
|---|---|
| check everything (before "done") | `scripts/check` |
| one crate | `cargo test -p phx-engine` |
| one test | `cargo test -p phx-domain <name>` |
| lint, format | `cargo clippy --workspace --all-targets` · `cargo fmt --all` |
| the page | `cd ui && npm test && npm run build && npm run tools` |
| the window, live | `node scripts/dev.cjs` |

A fresh clone does not compile until the page is built (`ui/dist` and `ui/dist-tools` are embedded):
`(cd ui && npm ci --ignore-scripts) && scripts/studio && (cd ui && npm run build && npm run tools)`.

## Read when you need it

| File | When |
|---|---|
| `docs/USING.md` | what the user sees: every part of phx that the README does not explain, what leaves the computer, files and variables |
| `docs/ARCHITECTURE.md` | finding where something happens |
| `docs/CHANGING.md` | adding a command, a tool, a page command, a setting, a saved file |
| `docs/TESTING.md` | writing or running tests |
| `crates/engine/CLAUDE.md`, `apps/cli/CLAUDE.md`, `ui/CLAUDE.md`, `studio/CLAUDE.md` | working in that folder |

Every module starts with a `//!` comment that says what it is for: `grep -rn '^//!' crates/*/src apps/*/src` is the index.
When a change makes one of these documents or the README wrong, fix it in the same change.

## Rules

1. **KISS.** No trait with one implementation, no layer that only forwards, no option nobody uses, no feature that was not asked for.
2. Comments say why, not what. Code, messages and interface in English.
3. Before saying it is done: `scripts/check`. A fix comes with a test that fails without it.
4. Tests use temporary folders and a fake `claude`. Never a real model, the network, the desktop or the user's files.
5. No `unwrap`, `expect` only on constants. Errors the user should read say what happened and what to do.
6. Nothing of a company, of people or under someone's copyright goes in this repository.

## What must not break

- **One computer.** phx keeps its data here and shares it with no other machine or database. The only thing it looks for
  by itself is a newer release.
- **Masking**: what goes out passes through `phx_domain::redact` first. What cannot, and everything else that leaves the computer, is in
  the table of `docs/USING.md`: something new that goes out is a new line there.
- **Permission**: what spends money, sends code out or changes the user's files asks first (`phx_domain::always_ask`).
  With `/autoapprove on` a reviewer answers for the user (`crates/engine/src/judge.rs`): what has a danger is never judged by
  DeepSeek, an answer that is not a clear yes is a no, and when nobody can judge, the user is asked.
- **Delivery** (`crates/engine/src/delivery.rs`): what a model says it finished is checked. A model may only make a verdict
  worse, its quotes are looked up in the files, and what did not run is told as not verified. Every git project the agent
  changed is checked, not only the folder of the tab.
- **Agents that were cut short** go on only when the user says so, within the limits they had. Of what they knew, phx keeps only
  the masked summary of `crates/domain/src/unfinished.rs`.
- **Work projects**: code of a folder marked with `/work` never goes to DeepSeek.
- **The open project is not trusted**: nothing of its folder is executed or obeyed by phx itself. A flow that came with it waits on
  its card until the user runs it. The commands that check a finished work run only after the user, or the reviewer of `/autoapprove`, allowed them, and again when one changes.
  They run isolated (`crates/trust/src/isolation.rs`), and when that is not possible they do not run: only the user turns it off.
- **The window has no server**: no TCP port is opened, except the model proxy on 127.0.0.1, which asks for a token.
- **Saved data** is written whole (`phx_base::files`) or appended (`phx_base::jsonl`), in the formats of the TypeScript version.
- **Child processes** come from `phx_base::shell` (own group, killed on drop) and always have a limit of time or an owner.
- **Secrets** never appear in arguments of a process, logs or error messages; files with them are written with `write_private`.
