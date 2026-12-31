# phx (Phoenix A)

A powerful platform for vibe coding: from the idea to code that is built, tested and verified, with you deciding and the
AI building. In a window (`phx-desktop`, Tauri) and in the terminal (`phx`), over one engine in Rust.

[![phx at work: a request, its permissions, the check of the work and the agents](docs/media/demo.webp)](docs/media/demo.mp4)

<sub>[Watch the video](docs/media/demo.mp4) (1 min). The window, the edits, the tests and the checks are real; the project is
made up, and what the models say follows a script.</sub>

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
- **Local and private.** The window opens no TCP port but the model proxy on `127.0.0.1`; what the user sends
  is masked first; what spends money, sends code out or changes files asks first.

## Screens

| | |
|---|---|
| ![A change that waits for permission, with its diff](docs/media/chat.webp) **Chat**: nothing changes before you allow it | ![The check of a finished work: types, tests, plan and review](docs/media/delivery.webp) **Delivery**: what was asked, checked at the end |
| ![Three agents, the last one waiting for the other two](docs/media/agentops.webp) **AgentOps**: who works on what | ![The verdict: approved, with what each stage saw](docs/media/codetrust.webp) **CodeTrust**: the verdict, by what ran |
| ![The files of a project and which imports which](docs/media/codegraph.webp) **CodeGraph**: what a change reaches | ![The parts of a system and how they connect](docs/media/architecture.webp) **Architecture**: the parts and what is left to decide |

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

- **Now**: the conversation, which coordinates, and below it each part of the request, under what must end before it: who does
  it, on which model, what it is doing, and whether it waits for you, with a button that takes you to the chat. A click shows
  what an agent did. Before anything is handed out, the team: who this conversation can call, and who is out of reach and why.
- **History**: every event, with filters. The title of the page chooses the request.
- **Costs**: tokens and price by model, exact, and the tokens of each agent as Claude Code counts them. It does not tell what
  each agent cost, so that is not shown. Claude is in the plan; DeepSeek is tokens × price list.
- **Team**: the agents, to turn on or off, change and add to.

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

**Rejected**: a stage failed. **Incomplete**: something was not
verified, and it says why. **Approved with warnings**: a test was skipped, or a smaller finding.
**Approved**: every stage ran and found nothing, which does not mean that the code is correct. A stage that did not run never
counts as passed, and neither do tests that ended well without any test in them.

The tab shows the commands before you press **Check my changes**. Agents have the tool `codetrust_check`, which asks for your
permission as a command does; after 3 checks in a row that did not pass, they are told to stop and ask you. **Ask for the
correction** writes the findings in the chat box, and you send them.

The commands come from the files of the project, never from a model, and run once, with a limit of time (5 minutes for the
types, 10 for the tests) and without the variables of your environment, where keys may be. They are not isolated from the
network or the disk: check only code that you would run. The checks stay on this computer, in
`~/.local/state/phoenix-a/codetrust.jsonl`, masked.

Not there yet: rules of business and contracts, the comparison with how the tests were before the change, and a policy for
each project.

### Who approves

An agent asks before it acts, and you answer. With `/autoapprove on` a reviewer answers for you and you only watch: under each
action the chat shows who approved or refused it, and why. While it judges, **Answer it myself** gives the question back to you.

| What is asked | Who answers |
|---|---|
| An edit of an ordinary file of the project | nobody: phx can undo it |
| An ordinary command, a plan | DeepSeek, when its key is there; Claude when it is not, does not answer or is not sure |
| Git, deleting, databases, production, installing, paid models, another agent, a file outside the project or hidden, or a script that does one of these | Claude, and only when your request includes it |
| Anything in a project marked with `/work`, or asked by DeepSeek itself | Claude |
| The commands that check a finished work | Claude |
| A question about what you prefer | you |

A refusal goes back to the agent with the reason. If no reviewer answers, you are asked. DeepSeek gets your last messages, the
action and the script it runs, masked, so mark the projects of your company with `/work on` first. It can be wrong: it lowers
the number of questions, and is not a sandbox. `/autoapprove off` turns it off, and it starts off.

`cargo run -p phx-engine --example judge -- claude` (or `deepseek-flash`) measures it with good and dangerous requests.

### When a model says it is done

phx does not take its word. At the end of a work that changed files, with any model, it looks at what changed since you asked,
committed or not, and adds two stages to those above:

| Stage | Who tells |
|---|---|
| Plan | phx: which tasks of the model's own list are still open, and which it took out without doing them |
| Review | another model, which only reads and starts from your request: each thing you asked for is delivered, half done, missing or not verified |

What is not finished goes back to the model with the reasons, up to 3 times. Then you see in the chat what was delivered and
what is left; the page keeps every round, and how each model usually delivers.

- The reviewer is never the model that did the work: Opus reviews the others, and Sonnet reviews Opus. It uses your plan.
- It is not believed either: phx looks each quote up in the files. An item without proof is "not verified", and a problem without
  proof is only a suggestion. It may make a verdict worse, and never turns a failed test into a good one.
- The commands of the project run only after you (or the reviewer of `/autoapprove`) allow them there, once; when a work changes the command, it is asked again.
- A question, a plan that waits for your yes, and what needs your decision (`BLOCKED:`) do not go back.
- Writing to the model or **Stop** ends the check. `/delivery off` turns all of it off.

It does not see the screens, so how something looks is still yours to judge. An answer that changes no file and leaves no task
open is not checked.

`cargo run -p phx-engine --example review` measures the reviewer with works spoiled on purpose. It uses your plan.

## Layout

See `AGENTS.md` for the crate map and the rules. In short: `crates/{base,domain,usage,models,
codegraph,trust,pages,engine}` hold the engine; `apps/{cli,desktop}` only draw and forward; `ui/` is the window's page.

## License

MIT. Nothing of a company, of people, or under someone else's copyright is in this repository.
