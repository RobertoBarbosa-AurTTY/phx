# Learning panel (/learning)

Is phx getting better, and where? The models never learn from use: what improves is phx around them
(books, prompts, which model gets which task). The proof is the same fixed tasks, measured again.

| Command | Does |
|---|---|
| `/learning` | opens the panel, full screen (`/learning <model>` draws that model's curve) |
| `/learning mark <text>` | notes what you changed, so it shows on the curve |
| `bun run bench` | runs the 10 fixed tasks 5 times on Sonnet: once a week, and after a change |
| `bun run bench --models sonnet,deepseek-flash,ollama:qwen3:4b --reps 5` | compares models |
| `knowledge/.venv/bin/python -m phx_knowledge.cli eval` | tests the book search: colours the map |

## Inside the panel

`tab` or `1` `2` `3` change panel, the arrows move its selection, and the mouse does both. On the map
`n` goes to the next stretch the search misses and `⏎` opens it in the book reader. `r` measures now
(it asks first: it spends the Claude plan) and the curve follows along; `esc` goes back to the chat
and the measurement goes on.

## How to read it

- **Curve**: a rise smaller than the light band may be chance. A mark sits on the first week measured
  from the change on.
- **Who solves what**: ◆ is the cheapest model with 80% or more. It is advice: phx does
  not switch models by itself.
- **Map**: each dot is a stretch of a book; lines join the closest stretches of different books. The
  colour says whether the search finds the right page, not whether an answer was right. Grey means no
  question in `knowledge/eval/questions.jsonl` reaches it.

## Where it lives

- `src/bench/tasks.ts`: the tasks and their graders, all by rule. Changing one changes the ruler: bump
  `TASK_SET`, and the curve starts again. Model code runs in bubblewrap, without network or home.
- `src/bench/run.ts`: the runner. Claude uses the plan (cost shown at API price), DeepSeek is paid, and
  an Ollama model that does not fit in the free memory is skipped. A call that fails is not recorded.
- `src/lib/learning.ts` (data, summary), `src/ui/overlays/learning.ts` (drawing, on the
  braille canvas of `src/text/canvas.ts`), `src/ui/input/learning.ts` (keys, clicks, measuring).
- Data: `~/.local/state/phoenix-a/{bench,learning-events}.jsonl` and
  `~/.cache/phoenix-a/knowledge/evals.jsonl`. This computer only; not synced.
