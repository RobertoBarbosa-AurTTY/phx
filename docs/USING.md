# Using phx

What is not in the [README](../README.md), which has the installation, the commands, the models, CodeGraph, AgentOps and CodeTrust.

- [The chat](#the-chat) · [Agents](#agents) · [Rules](#rules) · [Flows](#flows) · [Tickets](#tickets) · [Notes](#notes)
- [Memory](#memory) · [Library](#library) · [Architecture and Studio](#architecture-and-studio) · [Voice](#voice)
- [Tests and logs](#tests-and-logs) · [DeepClaude](#deepclaude) · [What is spent](#what-is-spent) · [Learning](#learning)
- [What leaves this computer](#what-leaves-this-computer) · [Files](#files) · [Variables](#variables)

## The chat

- **Agent and chat modes** (`Shift Tab`). In agent mode the model reads, edits and runs commands; in chat mode it has no tools.
- **Queue.** A message sent while phx answers waits for its turn. When you stop an answer, the queue waits for you too.
- **Context or aside.** A message marked *aside* sees the conversation, is answered, and leaves it with the next message in context.
  It needs a Claude session, so a Grok tab does not have it.
- **Undo.** An answer that changed files has an **undo** button, which puts them back.
- **Reply and edit.** You can answer one message of the conversation, or change one you sent.
- **History.** Conversations can be searched, opened again, archived and moved to the trash.

Each tab has its own folder, model and mode.

## Agents

`/agents` chooses who answers. An agent is a Markdown file in `~/.config/phoenix-a/agents`: its text is added to what the model is
told, and its header may have `name`, `description`, `model` and `effort`. Three come with phx: **Focus** (does only what was
asked), **Analytical** (looks for the cause first) and **Tutor** (teaches with hints). `/agents <name>` picks one directly and
`/agents default` goes back.

A project may have its own in `.phoenix-a/agents`; with the same file name, the project's is used. These are not the
[team](../README.md#agentops), which are the agents that a conversation hands work to.

## Rules

What you teach phx about how to work, told to every model from then on. Say it in the chat ("always…", "never…") and the model
saves it; `/rules` lists them and `/rules forget <number>` removes one. A rule is for one project, for one language or for
everything. There are at most 30, each of up to 400 letters, in `~/.local/share/phoenix-a/rules`.

## Flows

Steps that follow an event, in Markdown files: yours in `~/.config/phoenix-a/flows`, a project's in `.phoenix-a/flows`.

```markdown
---
name: Delivery
description: tests, commit and push when a demand is done
when: ticket-done
---
- $ git status --short
- Run the project's tests. If any fails, stop and show the error.
```

| `when` | It runs |
|---|---|
| `always` | never as steps: its text is a rule that the model always gets |
| `ticket-opened`, `ticket-done`, `ticket-cancelled` | after that change of a ticket, once you confirm in the chat |
| `manual`, or anything else | with `/flows <name>`, or from the list: one of yours right away, one of the project after you confirm |

A step with `$` is a command that phx runs, for up to 10 minutes; the flow stops when one fails. Any other step is an instruction
for the model. Flows are not told to a Grok tab.

**Flows that come with a project** are written by whoever wrote the project, and one with the file name of yours takes its place. So
phx never starts one by itself: a card says that it is from the files of the project and shows its steps, and nothing runs before
you press **Run**. Read the steps first: they run as any command of yours, without the [isolation](../README.md#isolation) of
CodeTrust. The text of an `always` flow, and of an agent in `.phoenix-a/agents`, is read by the model as `CLAUDE.md` is.

## Tickets

When you ask for a piece of work, the model opens a ticket, and closes it with what was done. `/tickets` lists the ones of the
project, and there you finish, cancel or reopen them; `/tickets off` stops the model from keeping them. Each one is a
Markdown file in `~/.local/share/phoenix-a/tickets`. Claude keeps them; Grok does not.

## Notes

`/notes` keeps your own notes, one Markdown file each, in `~/.local/share/phoenix-a/notes`. They stay on this computer, until you
press **Fix the writing**: it sends the whole note to Claude (Sonnet), **not masked**, because the text comes back to take its place.

## Memory

phx remembers each project by itself, in `~/.local/share/phoenix-a/memory`:

- a note for each conversation, written after each answer;
- *where we stopped*, which the model saves as the work goes on.

A new conversation starts knowing where the last one stopped, on any model. What is kept is masked first.

The window's **Memory** page has two views. **Mapa** draws one of three maps: what is remembered in each project (phx's memory and
Claude Code's own, which you can correct or move to the trash there), what is known (your rules and the subjects of your books),
and what fills the context of the latest conversation. **Livros** is the library. Part of this page is in Portuguese.

## Library

A search over your own books, on this computer. It is optional: `phx setup books` installs it (Python 3.11+ and large models).

- In the window, add a PDF (up to 300 MB), check its title and author, and wait for it to be indexed.
- Search by words, which is instant, or by meaning, which takes some seconds. In the terminal, `/library` lists the books and
  `/library <book> <page>` opens a page.
- The models can search them too, and cite the page with a link that opens it. They do it when you ask for the books.

The PDFs are in `~/.local/share/phoenix-a/library` and the index in `~/.cache/phoenix-a/knowledge`.

## Architecture and Studio

On the window's **Architecture** page, describe what you want to build, or have the agent read the code of a project that exists. The
drawing has the parts, the technologies of each and what passes between them; you can change it by hand or ask for the change.
It is saved in the project, as the [README](../README.md#architecture) says, and every model is told about it.

The **Studio** designs the screens of a project, in Material 3. They are asked for on the Architecture page, in the card of a web
app, and are kept in `docs/screens.json`. The AI inside the Studio is another one: it works only with a key that you type there.

## Voice

The window only. `phx setup voice` installs it, and the microphone button opens it. It hears and speaks Brazilian Portuguese.
`Space` talks, `M` mutes and `Esc` closes.

What you say is turned into text on this computer (Whisper). **The answer is spoken by an online voice of Microsoft
(`edge-tts`), so the text that is read goes to it, and it is not masked again.** When it does not answer, a voice of this
computer (Piper) speaks. The button that listens to one answer uses the same voice. Do not use the voice where the text of
the answers cannot leave the computer.

## Tests and logs

`/test` runs the tests of the project and keeps them running, with a score and a button that asks for the fix. The command is
the script called `test`; without one, the agent looks for a safe command, and it is kept for that folder. `/test <command>`
sets it and `/test new` looks for it again. It runs as if you typed it in a terminal, without isolation.

`/logs` follows the container that is running, `/logs <container>` one of them, and `/logs <command>` what a command says, such as
`/logs tail -f app.log`. Errors are marked, and the part of one can be sent to the chat.

## DeepClaude

Claude decides, plans and reviews; DeepSeek does the cheap work:

| Claude hands out | To | Price |
|---|---|---|
| summaries, documentation, lists taken from files | the free model (SandBase) | free, up to 200 requests a day for each key |
| a small piece of code with a test | DeepSeek, on a **copy** of the repository | paid; asks you first |

The code comes back as a patch, with the result of the test that phx ran. Your folder changes only when Claude has read the
patch and you allow it. In a project marked with `/work` the
second line is off; the first still works, masked.

## What is spent

| | |
|---|---|
| `/usage` | how much of the Claude plan is used |
| `/spending [days]` | use and cost for each day and model |
| `/trace [lines]` | the latest calls: request, model, tokens, cost, time and result |
| `/balance` | DeepSeek: money left, cost of the conversation and peak hours |
| `Ctrl D`, `Ctrl H` | today's use, and today's requests of every model |

Claude is in the plan: its price is shown only to compare.

## Learning

`/learning` shows whether phx is getting better. The models do not learn from use; what changes is phx around them. It is measured
by fixed tasks, each graded by a rule, that `phx bench` runs: **it uses the plan, and DeepSeek is paid**.
`/learning mark <what changed>` writes down a change, to see what came after it.

## What leaves this computer

| What | Goes to | Masked |
|---|---|---|
| the text of your messages | the model of the tab | yes, unless `/filter off` |
| the pictures you paste | the same | **no** |
| the files and results that the model of the tab reads | the same | **no**: it works with the real files; with the filter on, Claude does not read `.env` |
| text work handed out by DeepClaude (first line of [its table](#deepclaude)) | SandBase | yes, and with more rules |
| code handed out by DeepClaude | DeepSeek | **no**: it works on a real copy; it asks you first, and `/work on` forbids it |
| an action to be judged by `/autoapprove` | DeepSeek or Claude | yes; Claude may also read the files of the project, as they are |
| a finished work to be reviewed (`/delivery`) | Claude | the request and the summary, yes; the files it reads, **no** |
| a note, with **Fix the writing** | Claude | **no** |
| what you ask of the AI of the Studio, and the screens | OpenAI, Anthropic, Google or DeepSeek, by the key you typed | **no** |
| the topic of `radar_search` | Grok | yes |
| the answers read by the voice | Microsoft | **no** |
| the names of the technologies drawn in Architecture, to get their logos, once each | svgl, GitHub, jsDelivr and the sites of the brands | no: only the name goes |
| a video of an answer, when you press play | YouTube | no: only which video |
| a key, to be checked, and the question of how much money is left | the service of the key | no: it is its own key |
| a look for a newer release, and the downloads of `phx setup` | GitHub; PyPI and Hugging Face | nothing of yours is sent |

This is what phx sends by itself. What an agent runs, such as `git push` or `curl`, goes where the command says, and is asked to you.

The mask hides keys, tokens, passwords, the values of `.env`, CPF, CNPJ, e-mails, phones and private network addresses. Your own
terms (company, clients, systems) go in `/filter terms`, one on each line. It works by the shape of the text, so it can miss something.

`/work on` marks the project of the tab: Claude does not hand its code to DeepSeek to be changed.

## Files

| In | |
|---|---|
| `~/.config/phoenix-a` | `config.json`, `web.json` (the tabs of the window), the keys, `mask.txt`, `agents/`, `flows/`, `team/` |
| `~/.local/share/phoenix-a` | `tickets/`, `rules/`, `memory/`, `notes/`, `library/` |
| `~/.local/state/phoenix-a` | `usage.jsonl`, `trace.jsonl`, `agentops.jsonl`, `codetrust.jsonl`, `bench.jsonl`, `work.json`, `tests.json`, `unfinished-agents/` |
| `~/.cache/phoenix-a` | `codegraph/`, `knowledge/`, `voice/` |
| a project | `.phoenix-a/agents`, `.phoenix-a/flows`, `docs/architecture.json`, `docs/screens.json` |

To keep a copy of what is yours, copy the first two.

## Variables

| Variable | |
|---|---|
| `DEEPSEEK_API_KEY`, `SANDBASE_API_KEY`, `SANDBASE_API_KEY_B` | the keys, instead of `/deepseek` and `/sandbase` |
| `PHX_LIBRARY`, `PHX_KNOWLEDGE_INDEX`, `PHX_NOTES_DIR` | other folders for the books, their index and the notes |
| `PHX_PLAIN_ICONS=1` | the terminal without the icons of a Nerd Font |
| `PHX_NO_UPDATE_CHECK=1`, `PHX_NO_NOTIFY=1` | no look for a newer release; no notifications |
| `PHX_WHISPER`, `PHX_SPEAK`, `PHX_VOICE` | the model that hears, the online voice and the voice of this computer |
| `PHX_EMBED_MODEL`, `PHX_RERANK_MODEL` | the models that search the books by meaning |
| `PHX_KNOWLEDGE_DIRS` | more folders with books, separated by `:` |
| `PHX_KNOWLEDGE_SNAPSHOT` | the file where the search of the books exports its index, and restores it from |
| `PHX_KNOWLEDGE_IDLE` | seconds without use until the search lets go of the memory of its models (600) |
| `CTUI_RADAR_LIMIT` | searches of `radar_search` a day (10) |

The other variables that begin with `CTUI_` are set by phx for the programs it starts.
