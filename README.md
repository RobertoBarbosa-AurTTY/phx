# phx (Phoenix A)

A platform for vibe coding: from the idea to code that is built, tested and verified, with you deciding and the
AI building. In a window (`phx-desktop`, Tauri) and in the terminal (`phx`), over one engine in Rust. It drives
[Claude Code](https://claude.com/claude-code), so the `claude` command must be installed and signed in.

[![phx at work: a request, its permissions, the check of the work and the agents](docs/media/demo.webp)](docs/media/demo.mp4)

<sub>[Watch the video](docs/media/demo.mp4) (1 min). The window, the edits, the tests and the checks are real; the project is
made up, and what the models say follows a script.</sub>

| | Where | What it is |
|---|---|---|
| [Chat](docs/USING.md#the-chat) | both | Claude Code and other models in your folder, in up to 9 tabs, with permissions, tickets and undo |
| [Architecture](#architecture) | window | The parts of the project, the technologies, the PRD, the SPEC and the rules the agents read |
| [Studio](docs/USING.md#architecture-and-studio) | window | Design the screens; the agent builds them as they were drawn |
| [AgentOps](#agentops) | window | Who works on a request, on what and since when |
| [CodeGraph](#codegraph) | window; tools for Claude Code | What TypeScript, JavaScript, Python, Rust and Go code is made of, and what a change reaches |
| [CodeTrust](#codetrust) | window; a tool for Claude Code | Whether a change is verified, by what ran: TypeScript, JavaScript and Rust ([others](#languages) only in part) |
| [Memory](docs/USING.md#memory) and [library](docs/USING.md#library) | both (the maps: window) | What is remembered, and your books, at hand for you and the agents |
| [Voice](docs/USING.md#voice) | window | Talk to the chat and hear the answer |

The window opens no TCP port but the model proxy on `127.0.0.1`; what you send is masked first; what spends money, sends
code out or changes files asks first. Some things go out as they are, such as the files that a model reads and the answers read by
the voice: see [what leaves this computer](docs/USING.md#what-leaves-this-computer).

**[Using phx](docs/USING.md)** has the rest: the chat, agents, rules, flows, tickets, memory, library, Studio, voice, costs and files.

## Screens

| | |
|---|---|
| ![A change that waits for permission, with its diff](docs/media/chat.webp) **Chat**: nothing changes before you allow it | ![The check of a finished work: types, tests, plan and review](docs/media/delivery.webp) **Delivery**: what was asked, checked at the end |
| ![Three agents, the last one waiting for the other two](docs/media/agentops.webp) **AgentOps**: who works on what | ![The verdict: approved, with what each stage saw](docs/media/codetrust.webp) **CodeTrust**: the verdict, by what ran |
| ![The files of a project and which imports which](docs/media/codegraph.webp) **CodeGraph**: what a change reaches | ![The parts of a system and how they connect](docs/media/architecture.webp) **Architecture**: the parts and what is left to decide |

## Requirements

| For | Needed |
|---|---|
| running | Linux, or Windows for the window only (built from the source; the releases are for Linux); `claude` (Claude Code) in the `PATH`, git |
| checking work isolated | `bubblewrap` (Linux): without it, [the types and the tests do not run](#isolation) until you say so |
| the window | WebKitGTK 4.1 and GTK 3 (to build also `librsvg`) |
| building | stable Rust (`rust-toolchain.toml`), Node 22.12+ or 24+ with npm |
| books and voice (optional) | Python 3.11+ |
| Grok (optional) | the `grok` CLI |

## Build

The window's page is built first: the desktop program carries it, and does not compile without it.

```sh
(cd ui && npm ci --ignore-scripts)
scripts/studio                          # the studio, into ui/public/m3 (once, and after changing studio/)
(cd ui && npm run build && npm run tools)

cargo run -p phx                        # the terminal
cargo run -p phx-desktop                # the window
```

```sh
node scripts/dev.cjs    # the window, live: ui/ shows at once, a change in apps/ or crates/ rebuilds and reopens it
scripts/check           # every check; what could not run here is listed as NOT CHECKED
scripts/release         # both binaries and the tar.gz that /update downloads, in dist/
```

## Install

On Arch Linux, from the working tree:

```sh
cd packaging && makepkg -si     # phx, phx-desktop, the .desktop launcher and the icon
```

Elsewhere, put the two binaries of `scripts/release` in `~/.local/bin`. A phx installed by a package is the package's to
update; one in `~/.local/bin` updates itself.

Once an hour phx asks GitHub whether a newer release is out. When there is one, the status bar offers it: one click (or
`/update`) downloads it, checks it and starts phx again. `PHX_NO_UPDATE_CHECK=1` turns the look off.

## Use

```sh
phx [folder]                  # the terminal, on that folder
phx-desktop [folder]          # the window
phx [folder] --focus          # focus mode (bspwm only): usable only as the one window, in fullscreen; --tui stays in the terminal
phx setup books               # a local search over your books (~/.local/share/phoenix-a/library, or PHX_LIBRARY)
phx setup voice               # the voice of the window
phx bench [--models a,b]      # the fixed tasks of /learning on these models: uses the plan, and DeepSeek is paid
```

In the message box, `/` runs a command, `@` mentions a file and `!` runs a shell command whose output goes with your next
message. `F1` lists the shortcuts; `Ctrl K` lists the commands.

`Esc` twice, within 3 seconds, stops the answer: one alone only asks, so that a slip does not cost it. What was done stays, the
chat says where it stopped, and a new message goes on from there.

| Commands | For |
|---|---|
| `/new` `/tab` `/close` `/chat` `/agent` | conversations, tabs, and talking only or acting |
| `/model` `/effort` `/deepclaude pro\|flash` | the model of the tab |
| `/deepseek` `/sandbase` `/secret NAME` | keys and passwords, asked in a box, never in the chat |
| `/agents` `/flows` `/rules` `/notes` `/tickets` | how the work is done and what was asked |
| `/test` `/logs` | tests in watch mode; a container or a command, with its errors marked |
| `/delivery` `/autoapprove` | [checking finished work](#when-a-model-says-it-is-done) and [who approves](#who-approves) |
| `/resume` | [agents that were cut short](#agentops) go on; `/resume drop` forgets them |
| `/isolation on\|net\|off` | [what the commands of a check reach](#isolation) |
| `/filter` `/work` `/economy` | masking, work projects, pruning of old tool results on the free model |
| `/usage` `/spending` `/trace` `/balance` `/learning` `/details` | what was spent, how it is going, and the steps of an answer |
| `/library` `/update` `/help` | books, new version, shortcuts |
| `/nvim` `/theme` `/sidebar` `/quit` | terminal only |

Claude Code's `/context`, `/compact`, `/cost`, `/init`, `/review` and `/security-review` also work, except in a Grok tab.

### Models

| In the picker | Runs on | Needs |
|---|---|---|
| DeepClaude, DeepClaude Opus | Sonnet or Opus, which may hand cheap work to DeepSeek | `claude`; a DeepSeek key for what is handed out |
| Sonnet, Opus, Haiku | Claude | `claude` |
| Grok, Grok Fast | the `grok` CLI | `grok` |
| DeepSeek Pro, DeepSeek Flash | DeepSeek inside Claude Code, paid per use | a DeepSeek key |
| DeepSeek free | SandBase inside Claude Code, with a daily limit | a SandBase key |

With `grok` installed, Claude also gets `radar_search`, which asks Grok what is new on X and the web.

### Where things are kept

The folder is called `phoenix-a`: it is shared, in the same formats, with the TypeScript version that came before. All of
it follows `XDG_*`.

| Folder | What |
|---|---|
| `~/.config/phoenix-a` | settings, keys, `agents/`, `flows/`, `team/`, `mask.txt` |
| `~/.local/share/phoenix-a` | tickets, rules, memory, notes, books |
| `~/.local/state/phoenix-a` | usage, trace, checks, events |
| `~/.cache/phoenix-a` | what can be made again |

Nothing is synchronized with another computer.

## Architecture

The window's **Architecture** tab draws the parts of a project and how they connect, with the technologies of each, and
holds its `docs/PRD.md`, `docs/SPEC.md` and `CLAUDE.md`. The drawing is saved in `docs/architecture.json`; the text the
agents read, `docs/architecture.generated.md`, is made from it. The screens of the **Studio** are kept in `docs/screens.json`.

## CodeGraph

The window's **CodeGraph** tab reads the TypeScript, JavaScript, Python, Rust and Go of the project that is open in the chat
(`oxc` and `tree-sitter`; nothing is run) and draws which file needs which, the symbols, which function calls which, what a
change may reach, the circular imports and the size of each folder. It leaves out what git ignores. Files that did not change
are not read again: what was parsed is kept in `~/.cache/phoenix-a/codegraph`.

A click on a file shows what it calls and who calls it, each with its line, and the list of symbols counts the calls of each one.
Here and in AgentOps, **Center**, or a double click on the background, brings the whole drawing back in sight.

Claude Code gets the same answers in short, with file and line, from the tools `codegraph_impact`, `codegraph_file`,
`codegraph_find`, `codegraph_path` and `codegraph_cycles`. It gets them in a folder that has, in it or right inside, a
`package.json`, `tsconfig.json`, `deno.json`, `Cargo.toml`, `go.mod`, `pyproject.toml`, `setup.py`, `setup.cfg` or
`requirements.txt`.

| | A file needs another by | It follows |
|---|---|---|
| TypeScript, JavaScript | its imports | `paths` of each `tsconfig.json`, `imports` of each `deno.json`, packages |
| Python | its imports | relative imports, packages, `src/`, the folders above the file and those with a `pyproject.toml` |
| Rust | `use`, and paths such as `crate::pay::tax()` | modules by their place on disk, and the crates of the workspace by their name |
| Go | the names it uses of its package and of those it imports | the `go.mod` of each module |

### What it does not see

In every language, a call is told only when its name says which function it is: `pay()`, `shop.pay()`, `Cart::new()`, and
`self.total()` inside of `Cart`. A call through a value, `cart.total()`, needs the type of `cart` and is **not** listed, so a
function without callers is not a function that nobody calls. Calls into packages from outside the project are left out. The
same name called twice in one function is shown once, on its first line.

| Language | Limits |
|---|---|
| TypeScript, JavaScript | Methods are not symbols, and `this.name()` is not followed. What `require` or `import()` returns is an import, but its calls are not followed. Neither is a name that a file exports under another name with `export { a as b }`. `<Card/>` counts as a call of `Card`. |
| Python | A method that comes from a base class is not found, nor are classes inside others, `importlib` and changes to `sys.path`. In a folder without `__init__.py`, a file with the name of a module of Python is taken for it. An absolute import that is not found is taken for a package, not for a mistake. |
| Rust | `mod x;` alone is not a relation. Not read: `#[path]`, macros that write code, features, and dependencies renamed in `Cargo.toml`. What is given to a macro, as in `assert_eq!(pay(1), 2)`, is read by the look of the words. A `use` inside a function counts for the whole file. A path that leads nowhere is not reported. Tests inside a file do not make it a test. |
| Go | A file for each system or build tag is not told apart: the first that declares the name is used. A package whose name is not the end of its path has to be imported with a name; without one, all of its files are related. Methods that come from an embedded type, `replace` and `vendor` are not followed. |

In Python, Rust and Go, a name that is also given to a variable or a parameter of the same function is not followed in it.
Circular imports are looked for only where they can break a program: TypeScript, JavaScript and Python.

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

**Closing phx.** Agents work inside phx: closing it, stopping the conversation or a crash ends them. Those that were cut short
are **resumable**, and nothing goes on by itself: you say so. When phx opens again the chat tells who they are, and AgentOps
marks them, with **Resume** and **Forget it** in the details, and the requests that have one in the list. In the chat, `/resume`
goes on with those of the conversation and `/resume drop` forgets them.

- The conversation of the agent opens and tells it to go on, with all that it knew; its task, its request and the list of tasks
  are the same. What it was doing when it was cut may be half done, and it is told to look at the files first.
- The limits are the same: at most 3 at the same time, only the minutes that were left, and not after agents failed twice at
  the task. Only on the provider it worked with: what it read does not go to another company.
- An agent that ended, failed, ran out of time or was stopped with **Stop** is not resumable. A model cannot start one that
  was cut again without your permission.
- phx keeps, in `~/.local/state/phoenix-a/unfinished-agents`, only who the agent is, its task, its last action, the time it
  worked and the list of tasks: masked, cut, and readable only by you. What it read and said stays with Claude Code, which
  keeps its conversations as they were, not masked, in `~/.claude/projects`, for 30 days by default; after that it is not
  resumable. After a crash phx takes up to a minute to offer them, to be sure that no other phx follows them. Work handed to
  DeepSeek is not kept.

Not there yet: what the agents of an agent do, and a limit of tokens for each agent.

## CodeTrust

An agent that says "done, all tests pass" proves nothing. The window's **CodeTrust** tab checks what is different from the last
commit and gives a verdict made only of what was seen:

| Stage | What runs |
|---|---|
| Changes | git. It also tells a change that makes itself easier to approve: a test deleted or turned off, the types silenced, the command that checks changed |
| Types | the script `typecheck`, or `tsc --noEmit`, `deno check`, `cargo check` |
| Tests | the command saved by `/test`, or the script `test`, or `cargo test` |

**Rejected**: a stage failed. **Incomplete**: something was not
verified, and it says why. **Approved with warnings**: a test was skipped, or a smaller finding.
**Approved**: every stage ran and found nothing, which does not mean that the code is correct. A stage that did not run never
counts as passed, and neither do tests that ended well without any test in them.

The tab shows the commands before you press **Check my changes**. Agents have the tool `codetrust_check`, which asks for your
permission as a command does; after 3 checks in a row that did not pass, they are told to stop and ask you. **Ask for the
correction** writes the findings in the chat box, and you send them.

The commands come from the files of the project, never from a model, and run once, with a limit of time (5 minutes for the
types, 10 for the tests), without the variables of your environment, where keys may be, and [isolated](#isolation). The checks
stay on this computer, in `~/.local/state/phoenix-a/codetrust.jsonl`, masked.

Not there yet: the types and the tests of Python and Go, rules of business and contracts, the comparison with how the tests were
before the change, and a policy for each project.

### Languages

CodeTrust runs the tools of fewer languages than CodeGraph reads:

| A change in | Types | Tests | Best verdict |
|---|---|---|---|
| TypeScript | yes | yes | Approved |
| JavaScript | when the project has a `typecheck` script that calls `tsc`, or a `tsconfig.json` | yes | Approved |
| Rust, in a folder with a `Cargo.toml` | yes | `cargo test`, whatever `/test` saved | Approved |
| Python, Go, Java, C#, PHP and others | no | no: what `/test` saved is **not** used for them yet | Incomplete |

For the last ones it still tells what changed and, at the end of a work, [another model reviews it](#when-a-model-says-it-is-done).
A test turned off is noticed in TypeScript, JavaScript and Rust; silenced types, only in TypeScript.

### Isolation

On Linux the types and the tests run inside [bubblewrap](https://github.com/containers/bubblewrap), which needs no root:

| | Inside |
|---|---|
| Network | none; only `localhost`, and nothing of your computer answers there |
| The project (its whole repository) | read and write, because builds and tests write in it; `.git`, `.claude` and `.mcp.json`, when they exist, only read |
| `/usr`, `/etc`, `/opt` and the tools and packages of your home folder (`~/.cargo`, `~/.rustup`, `~/.bun`, `~/.nvm`, what is in the `PATH`…) | only read, without the keys of `cargo` |
| Your home folder, `/tmp` | empty, and thrown away at the end |
| Your other files, other disks, `/run` (Docker, the desktop) and other programs | not there |

| `/isolation` | |
|---|---|
| `on` | as above; how it starts |
| `net` | the same, with the network: for tests that need a server or a database |
| `off` | without isolation, as any program that you run |

It is one choice for every project, kept as `isolation` in `~/.config/phoenix-a/config.json`; the **CodeTrust** tab has it too.
Each stage says how it ran: in the tab, in the chat and in what the agent is told. When a command fails and what it says looks
like the network or the disk, the check says that the isolation may be why; it is still a failure.

phx never goes on without it by itself. When `bwrap` is not installed, or the system does not let it work (some distributions
restrict user namespaces), the commands do not run, the stage is "not verified", and it says why. On Windows there is no
isolation: it starts `off`, and the tab shows it.

What it does not do: a check can still change the files of the project, those that git ignores without being noticed, and read
a `.env` that is in it. It sets no limit of memory or processor. With `net`, a program also reaches what listens on your
computer. A project that needs a folder beside it, Docker, your `~/.gitconfig` or `~/.npmrc`, or packages that were not
downloaded yet, needs `off`. It is only for these commands: what an agent runs is asked to you, as before.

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

It checks the project where the work was done, also when the tab is open in another folder, such as your home: each git project
the agent went to and changed gets its own check. A file it edited in no git project is told as not verified. What a script
changes in a project that no command names is not seen.

It does not see the screens, so how something looks is still yours to judge. An answer that changes no file and leaves no task
open is not checked.

`cargo run -p phx-engine --example review` measures the reviewer with works spoiled on purpose. It uses your plan.

## Working on phx

[`AGENTS.md`](AGENTS.md) has the crate map and the rules; `docs/` has [the architecture](docs/ARCHITECTURE.md),
[how to make common changes](docs/CHANGING.md) and [testing](docs/TESTING.md).

## License

MIT. The studio is a modified copy of Material 3 Expressive Screen UI (MIT): see `studio/LICENSE` and `studio/NOTICE`.
