# apps/cli

The terminal only draws and forwards: a rule of the product belongs in `crates/engine` or `crates/domain`.

- `view/` and `overlays/` are functions of the state that return rows (`text/`); `keys.rs` and `mouse.rs` say what input does.
- What is here alone: focus, what is being written, what is open, scrolling (`app.rs`).
- Shortcuts are listed in `KEYS`, `overlays/simple.rs` (and in `ui/src/lib/commands.ts` for the window).
- See it working: `e2e/terminal-flow`, after `cargo build`.
