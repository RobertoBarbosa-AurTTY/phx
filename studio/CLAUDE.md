# studio

A vendored copy of Material 3 Expressive Screen UI (MIT) with small changes to run inside phx: see `README.md`, `LICENSE`
and `NOTICE`. Keep the changes small, so that it stays comparable with its origin. `packages/mcp/README.md` is the
original's and describes its own published server, not a part of phx.

- Build into phx: `scripts/studio` (writes `ui/public/m3`, not versioned).
- Check: `npm run typecheck && npm test`. Node 22.12+ or 24+.
