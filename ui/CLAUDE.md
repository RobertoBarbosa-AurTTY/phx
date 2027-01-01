# ui: the page of the window

React, Vite, Tailwind. It only draws what the engine says and forwards what the user does.

- `src/lib` has the logic (tested with vitest), `src/components` the screens; routes in `src/main.tsx`.
- `src/lib/engine.ts` mirrors `crates/engine/src/wire.rs` by hand. `src/lib/api.ts` mirrors `apps/desktop/src/commands.rs`.
- Nothing speaks HTTP: data comes through Tauri's `invoke` and the `phx://` pictures. The CSP is in
  `apps/desktop/tauri.conf.json`.
- `tools/` is the checker and guide agents use for a project's architecture; `npm run tools` builds it, and the desktop
  program embeds it.
- Check: `npm test && npm run build && npm run tools`.
