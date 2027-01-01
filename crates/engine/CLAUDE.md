# crates/engine

- One task owns the state. Never block it: slow work goes through `after(future, then)`, and `then` must cope with a tab
  or a box that is gone by the time it runs.
- `wire.rs` is the contract: a change there is also a change in `ui/src/lib/engine.ts` and `apps/cli`.
- Claude Code publishes no schema of its stream: only `stream.rs` knows its shape, reads it defensively, and its tests pin
  every message phx depends on.
- Tests: `tests/engine.rs`, against `tests/fake_claude.py`. See `docs/TESTING.md`.
- Common changes: `docs/CHANGING.md`.
