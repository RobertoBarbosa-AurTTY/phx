# Architecture

## One engine, two screens

```
apps/cli ──┐                      ┌── claude  (one process per tab, stream-json)
           ├── Ask ──► engine ────┼── grok    (one process per tab, ACP)
apps/desktop (+ ui) ◄── Patch ──┘ └── proxy on 127.0.0.1 ── DeepSeek / SandBase (inside claude)
```

- One task owns all the state (`crates/engine/src/lib.rs`). Everything reaches it as a job (`Handle::run`), so there are no locks.
- A screen sends `Ask` and receives `Patch` with only what changed (`crates/engine/src/wire.rs`, at most 25 a second).
- The window reaches the engine through Tauri commands (`apps/desktop/src/commands.rs` ↔ `ui/src/lib/api.ts`). The pages
  that only read (books, maps, CodeGraph, CodeTrust, architecture) are commands of their own, mostly over `crates/pages`.
- phx's MCP servers are the same program run as `phx mcp <tickets|memory|radar|deepseek|codegraph|codetrust>`
  (`crates/engine/src/mcp`). The book search is a separate server, in Python (`python/knowledge`).

## Where each thing happens

| Subject | Start at |
|---|---|
| slash commands, buttons | `crates/engine/src/commands.rs` |
| what a conversation is and how it changes | `crates/domain/src/{state,tab}.rs` |
| reading Claude Code's output | `crates/engine/src/{claude,stream}.rs` |
| starting and restarting a model's program | `crates/engine/src/sessions.rs` |
| system prompt added by phx | `crates/engine/src/prompts.rs`, `crates/engine/prompts/` |
| what always asks | `crates/domain/src/always_ask.rs` |
| `/autoapprove` | `crates/engine/src/judge.rs` |
| check of a finished work | `crates/engine/src/{delivery,review}.rs`, `crates/trust` |
| isolation of its commands | `crates/trust/src/isolation.rs` |
| masking | `crates/domain/src/redact.rs`, `crates/models/src/mask.rs` |
| models of the picker, DeepClaude | `crates/models/src/choices.rs` |
| keys, proxy, free quota | `crates/models/src/{keys,proxy,free}.rs` |
| agents that were cut short | `crates/domain/src/unfinished.rs`, `crates/engine/src/unfinished.rs` |
| team and AgentOps | `crates/domain/src/{team,agentops}.rs`, `crates/engine/src/agentops.rs` |
| memory, rules, tickets, flows, agents | `crates/domain/src/` |
| folders on disk | `crates/base/src/paths.rs` |
| settings | `crates/engine/src/settings.rs` (`config.json`, shared; `web.json`, the window's tabs) |
| update | `crates/engine/src/update.rs` (artifact names match `scripts/release`) |

Default texts the user can edit afterwards (agents, team, flows) are in `crates/domain/seeds/`: they are written only when
their folder does not exist yet, so changing a seed does not change an existing install.
