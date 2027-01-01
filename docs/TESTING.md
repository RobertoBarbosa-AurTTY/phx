# Testing

`scripts/check` runs, side by side: the tests and build of `ui`, the types of `studio`, `cargo fmt --check`, build, clippy,
`cargo test --workspace`, the end to end of the terminal (tmux, python3) and of the window (Xvfb, xdotool, ImageMagick,
xprop), and the tests of the book search (after `phx setup books`). Read the `NOT CHECKED` lines: those did not run.
It does not run the tests of `studio` (`cd studio && npm test`). CI runs neither of the end to end, nor the studio's types.

| What changed | Where its test goes |
|---|---|
| a rule | in the module, `#[cfg(test)]` (`crates/domain`) |
| the engine as a screen sees it | `crates/engine/tests/engine.rs` |
| the terminal | `e2e/terminal-flow`, `e2e/terminal-panels` |
| the window | `e2e/window-flow`; logic of the page in `ui/src/**/*.test.ts` |

- Never a real model, the network, the desktop or the user's files (`AGENTS.md`).
- The stand-ins are `crates/engine/tests/fake_claude.py` and `fake_grok.py`. Markers in a message choose what the fake
  does (`#slow`, `#perm`, `#push`, `#team`, `#plan`, `#work`…): the list is at the top of `fake_claude.py`.
- Engine tests run each in a process of its own with a temporary home: wrap a new one in `sandboxed`.
- `unwrap` is denied by clippy outside tests.
- With real models, by hand and only when asked, because they spend the plan or money:
  `cargo run -p phx-engine --example judge -- claude` and `cargo run -p phx-engine --example review`.
