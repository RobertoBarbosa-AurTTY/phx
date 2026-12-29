@AGENTS.md

# Rules of phx-web

- **No visible scrollbars, anywhere.** Every screen, list, menu, code block and dialog scrolls (wheel,
  touch, keyboard) without showing a bar. The global rule in `src/app/globals.css` does it: never
  remove it, and never set `scrollbar-width`, `scrollbar-color` or `::-webkit-scrollbar` in a component.
