# Working on phx

phx is a chat for Claude Code and other models, in a window (`phx-desktop`, Tauri) and in the terminal (`phx`), over one
engine in Rust. It is the Rust version of `phoenix-a` (TypeScript) and reads and writes **the same files, in the same formats**.

## Map

| Where | What | May depend on |
|---|---|---|
| `crates/base` | folders, files, dates, child processes | nothing of phx |
| `crates/domain` | the rules: masking, permission, tickets, agents, flows, memory, saved conversations | base |
| `crates/usage` | what was spent: usage, trace, dashboard, free quota | base, domain |
| `crates/models` | the backends (DeepSeek, SandBase, Grok), the local proxy, the MCP servers | base, domain, usage |
| `crates/codegraph` | the graph of a project of TypeScript or JavaScript: files, symbols, imports, cycles, what a change reaches | base |
| `crates/trust` | CodeTrust: what changed since the last commit, checked by the tools of the project, and the verdict; at the end of a work, also the plan of the agent and the review | base, domain |
| `crates/pages` | what the pages of the window read: books, maps, architecture, memories, voice | base, domain |
| `crates/engine` | the state of the chat and what changes it; the contract with the screens | all above |
| `apps/cli`, `apps/desktop` | terminal and window: they only draw and forward | all |
| `ui` | the page of the window (React, Vite) | the contract |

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
- **Masking**: what goes out passes through `phx_domain::redact` first.
- **Permission**: what spends money, sends code out or changes the user's files asks first (`phx_domain::always_ask`).
  With `/autoapprove on` a reviewer answers for the user (`crates/engine/src/judge.rs`): what has a danger is never judged by
  DeepSeek, an answer that is not a clear yes is a no, and when nobody can judge, the user is asked.
- **Delivery** (`crates/engine/src/delivery.rs`): what a model says it finished is checked. A model may only make a verdict
  worse, its quotes are looked up in the files, and what did not run is told as not verified.
- **Work projects**: code of a folder marked with `/work` never goes to DeepSeek.
- **The open project is not trusted**: nothing of its folder is executed or obeyed by phx itself. The commands
  that check a finished work run only after the user, or the reviewer of `/autoapprove`, allowed them, and again when one changes.
- **The window has no server**: no TCP port is opened, except the model proxy on 127.0.0.1, which asks for a token.
- **Saved data** is written whole (`phx_base::files`) or appended (`phx_base::jsonl`), in the formats of the TypeScript version.
- **Child processes** come from `phx_base::shell` (own group, killed on drop) and always have a limit of time or an owner.
- **Secrets** never appear in arguments of a process, logs or error messages; files with them are written with `write_private`.
