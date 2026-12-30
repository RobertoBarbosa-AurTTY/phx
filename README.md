# phx (Phoenix A)

A powerful platform for vibe coding: from the idea to code that is built, tested and audited, with you deciding and the
AI building. In a window (`phx-desktop`, Tauri) and in the terminal (`phx`), over one engine in Rust.

- **Architecture.** Draw the parts of the project and how they connect, choose the technologies, and write the PRD, the
  SPEC and the rules (`CLAUDE.md`) of the whole and of each part. The agents read it all before they write code.
- **Studio.** Design the screens; the agent builds them as they were drawn.
- **AgentOps.** Who works on a request, on what and since when. See [AgentOps](#agentops).
- **CodeGraph.** What the code is made of and what a change reaches, for you and for the agents. See [CodeGraph](#codegraph).
- **Agents.** Claude Code and other models work in your folder, in tabs, with permissions, tickets and undo.
- **Memory and library.** What the agents remember, and your books, at hand for them and for you.
- **Same engine, two faces.** The terminal and the window draw the same state from `crates/engine`; a feature
  that makes sense in both works in both.
- **CodeTrust.** Whether what an agent changed is verified, by what ran and not by what it says. See [CodeTrust](#codetrust).
- **Security built in.** A read-only **audit** of a folder (`phx audit`) and a live **attacker** of a running
  target (`phx attack`), each with the exact command or request that proves a finding. See [Security](#security).
- **Local and private.** The window opens no TCP port but the model proxy on `127.0.0.1`; what the user sends
  is masked first; what spends money, sends code out or changes files asks first.

## Build

Needs a recent stable Rust (`rust-toolchain.toml` pins it), Node, and — for the books and the voice — Python.

```sh
scripts/check        # every check, side by side: types, tests, the terminal and the window end to end
scripts/release      # both binaries + the window's page, and the tar.gz /update downloads
```

`cargo run -p phx` starts the terminal; `cargo run -p phx-desktop` the window (it builds the UI first).

## Install (Arch Linux)

```sh
cd packaging && makepkg -si     # installs phx and phx-desktop, the .desktop launcher and the icon
```

Or drop the two binaries from `scripts/release` into `~/.local/bin`. A phx installed by a package is the
package's to update; a phx in `~/.local/bin` updates itself.

Once an hour phx asks GitHub whether a newer release is out. When there is one, the status bar offers it: one click (or
`/update`) downloads it, checks it and starts phx again. `PHX_NO_UPDATE_CHECK=1` turns the look off.

## Optional parts

```sh
phx setup books      # the knowledge engine: a local, offline search over your library
phx setup voice      # offline speech: Piper (speak) and Whisper (listen)
```

## Security

Two layers, both of which the agent and the CLI run the same way, and neither of which calls a model.

- **Layer 1 — audit (reads the code).** `phx audit <folder>` runs gitleaks, osv-scanner and semgrep over a
  folder and groups the findings into subjects, sorted by what to do first, each carrying the exact command
  that found it. Secrets are masked; "no findings" is not a clean bill of health. The whole disk and the home
  folder are refused, so a scan never wanders off the project. `--json` / `--ndjson` stream the events.
- **Layer 2 — attacker (hits a running target).** `phx attack <url>` maps the site with a same-origin spider,
  then attacks every parameter it finds (XSS, SQLi, SSTI, SSRF, XXE, open redirect, upload, IDOR/BOLA, CSRF,
  command injection) plus site-wide checks (headers, exposed files, port recon). Each result keeps the
  request and response as replayable proof, and a `vulnerable` verdict is re-run to verify. **The scope is
  locked by the network:** a loopback target is your own copy and every attack runs; any other host needs
  `--authorized` (you confirm written authorization) and a write/rce attack needs `--destructive` on top. An
  unauthorized host gets nothing sent to it.

The window's **Security** tab runs both on the project that is open in the chat and draws a **map**: who gets in,
through which flaw, what that reaches, and the customer data. It takes the folder from the tab and the address from the
conversation, and only attacks this computer; it can also read a single file (an endpoint, a job, a script). Each flaw
shows the line to fix, what the running copy answered and what to do. "Cut" simulates a fix and shows how many paths are
left. What a flaw *reaches* is inferred from its kind, not tested. The terminal has the `secaudit` agent.

## CodeGraph

The window's **CodeGraph** tab reads the TypeScript and JavaScript of the project that is open in the chat (`oxc`; nothing
is run) and draws which file imports which, the symbols, what a change may reach, the circular imports and the size of each
folder. It follows the `paths` of each `tsconfig.json`, the `imports` of each `deno.json`
and what git ignores. Files that did not change are not read again:
what was parsed is kept in `~/.cache/phoenix-a/codegraph`.

Claude Code gets the same answers in short, with file and line, from the tools `codegraph_impact`, `codegraph_file`,
`codegraph_find`, `codegraph_path` and `codegraph_cycles`.

Every relation is an import written in the code. It does not say which function calls which, does not follow a symbol
through a re-export with another name, and does not read other languages yet.

## AgentOps

The window's **AgentOps** tab shows who works on each request while it is answered, and what was done before:

- **Live**: the conversation, which coordinates, and each agent with its model, task, state and last sign of life.
- **Graph**: who handed work to whom, and which part must end before another; while nobody works, the team that may.
- **Tasks**: the parts of the request: what waits and for what, what runs, what ended and what failed.
- **Timeline**: every event, with filters.
- **Costs**: tokens and price by model, exact, and the tokens of each agent as Claude Code counts them. It does not tell what
  each agent cost, so that is not shown. Claude is in the plan; DeepSeek is tokens × price list.
- **Agents**: the team, to turn on or off, change and add to.

**The team** is a folder, `~/.config/phoenix-a/team`, with one Markdown file per agent: architect, developer, debugger,
tester, reviewer and researcher to start from. The header has `name`, `description`, `model`, `can` (`read`, `edit`, `test`),
`minutes` and `enabled`; the text is what it is told. A change, in the tab or in the file, applies from the next message. Any other
agent that Claude Code offers (from a project, a plugin or itself), or that is seen working, registers itself in the tab.

An agent uses the provider of the conversation it is in. One whose model is DeepSeek is offered only in a conversation with
DeepSeek, and there every agent runs on the model of the conversation, whatever its file says.

**Order and limits.** The conversation splits the demand into tasks, says what each one needs and starts the agents; you approve
each one. What must not depend on the model is kept by phx: an agent whose task (`#2` at the start of its description) waits
for another, or for itself in a circle, is refused, and so is one for a task at which agents failed twice since your last
message. At most 3 work at the same time. One past its `minutes` (30 when not said; the time it waits for you does not count) is
stopped, and **Stop** in the details of an agent ends only that one.

**Try the team** writes a request in the chat box for up to three agents that only read; you send it.

It only shows what was reported: a model or a number of tokens that nobody told is "not reported", an agent that asks for
permission is waiting, not running, and one without a new action for 90 seconds is "quiet", which may be a long test or a
stall. The events stay on this computer, in `~/.local/state/phoenix-a/agentops.jsonl`, masked and cut.

Not there yet: what the agents of an agent do, a limit of tokens for each agent, and going on with agents after phx closes.

## CodeTrust

An agent that says "done, all tests pass" proves nothing. The window's **CodeTrust** tab checks what is different from the last
commit and gives a verdict made only of what was seen:

| Stage | What runs |
|---|---|
| Changes | git. It also tells a change that makes itself easier to approve: a test deleted or turned off, the types silenced, the command that checks changed |
| Types | the script `typecheck`, or `tsc --noEmit`, `deno check`, `cargo check` |
| Tests | the command of `/test`, or the script `test`, or `cargo test` |
| Security | gitleaks, semgrep and osv-scanner, those that are installed, on what changed; what was in other lines is not counted |

**Rejected**: a stage failed. **Needs your review**: a pattern that may be a serious flaw. **Incomplete**: something was not
verified, and it says why. **Approved with warnings**: a tool is missing, a test was skipped, or a smaller finding.
**Approved**: every stage ran and found nothing, which does not mean that the code is correct. A stage that did not run never
counts as passed, and neither do tests that ended well without any test in them.

The tab shows the commands before you press **Check my changes**. Agents have the tool `codetrust_check`, which asks for your
permission as a command does; after 3 checks in a row that did not pass, they are told to stop and ask you. **Ask for the
correction** writes the findings in the chat box, and you send them.

The commands come from the files of the project, never from a model, and run once, with a limit of time (5 minutes for the
types, 10 for the tests) and without the variables of your environment, where keys may be. They are not isolated from the
network or the disk: check only code that you would run. The checks stay on this computer, in
`~/.local/state/phoenix-a/codetrust.jsonl`, masked.

Not there yet: rules of business and contracts, the comparison with how the tests were before the change, a review by another
model, a policy for each project, and holding a task of AgentOps until its check passes.

## Layout

See `AGENTS.md` for the crate map and the rules. In short: `crates/{base,domain,usage,models,security,
codegraph,trust,pages,engine}` hold the engine; `apps/{cli,desktop}` only draw and forward; `ui/` is the window's page.

## License

MIT. Nothing of a company, of people, or under someone else's copyright is in this repository.
