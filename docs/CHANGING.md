# Common changes

## A slash command

1. Name and description in `OWN`, `crates/engine/src/commands.rs`.
2. Answer it in `command()`. If a screen answers it by itself, add it to `FRONT`; if only the terminal has it, to `TERMINAL`.
3. If it runs without an argument, add it to `RUN_AT_ONCE` in `ui/src/lib/commands.ts`; if it opens a page, to `COMMAND_PAGES`.
4. The test `every_command_of_phx_is_answered_by_someone` must pass. Update the table in `README.md`, and `docs/USING.md` when it explains that part.

## Something new on the screen

1. State in `crates/domain/src/state.rs` or `crates/engine/src/view.rs`; the shape in `crates/engine/src/wire.rs`.
2. Mirror it by hand in `ui/src/lib/engine.ts`: nothing generates it.
3. Draw it in `ui/src/components` and in `apps/cli/src/view`: a feature that makes sense in both works in both.

## A command of the window (a page that asks for data)

`apps/desktop/src/commands.rs` (the function, and its entry in `all()`) and `ui/src/lib/api.ts`. The error is the sentence
the page shows.

## An MCP tool

`crates/engine/src/mcp/<server>.rs`: its schema in `tools()`, its answer in `call()`. Put it in `Server::allowed()` in
`mcp/mod.rs` only if it spends no money, sends no code out, runs nothing of the project and changes no file.

## A setting

`Settings` in `crates/engine/src/settings.rs`: the field, `values()` and `read()` with its default. Keys that phx does not
know stay in the file.

## A saved file

The folder comes from `phx_base::paths`. Write whole with `phx_base::files` (`write_private` for secrets) or append with
`phx_base::jsonl`. The formats are shared with the TypeScript version: do not change an existing one.

## A model

`CHOICES` in `crates/models/src/choices.rs`, and `crates/domain/src/model.rs` for what the name means.
