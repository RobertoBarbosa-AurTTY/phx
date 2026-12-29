# Knowledge Engine

The user's technical books, searchable by meaning and by words, with page citations. A Python
engine next to phx (TypeScript): Python where its ecosystem is stronger (local embedding models,
rerankers, PDF text), TypeScript for everything else.

```
library/*.pdf ──extract──▶ pages ──chunk──▶ chunks ──embed──▶ index.sqlite (~/.cache/phoenix-a/knowledge)
                                                                 │
        Claude ◀── library MCP (server.py) ◀── hybrid search ◀───┤
        you    ◀── phx reader (/library, library: links) ◀───────┘  (bun:sqlite, pages table)
```

## Install (each machine)

```sh
knowledge/setup.sh
```

It creates `knowledge/.venv`, installs the package, runs the tests and indexes `library/`. Run it
again after adding a book: unchanged books are skipped.

Indexing is done once, not once per machine. After it indexes or removes a book, `index` writes the
whole index, compressed, to `library/index.sqlite.gz`: commit it with the books. On another machine
`setup.sh` restores it into the cache before indexing, and since books are matched by file name and
content (not by path), every book in it is skipped. `phx-knowledge export` writes the snapshot by
hand; `restore` never replaces a local index that has a book the snapshot lacks. phx starts the `library` MCP in new
sessions as soon as the index exists; without it phx works as before.

## How a search works

1. **Words**: SQLite FTS5 (BM25, Porter stemming) picks 50 chunks.
2. **Meaning**: `intfloat/multilingual-e5-large` embeddings pick 50 chunks. It is multilingual, so a
   question in Portuguese finds passages of a book in English.
3. **Fusion**: reciprocal rank fusion merges both lists.
4. **Rerank**: `BAAI/bge-reranker-v2-m3` (int8) reads the top 24 next to the question and orders them.
5. Overlapping chunks of the same spot collapse into one result, cited as `library:<slug>#p<page>`
   (PDF page numbers, the ones the reader shows).

A version chosen in the lab of phx-web (`tuning.npz` beside the index, read by `tuning.py`) changes steps 2 and 3:
the weight of meaning against words, and a small trained change to the question's vector. Without the
file the search is the one above; deleting it goes back.

The models load on the first search of a session and are freed after 10 idle minutes
(`PHX_KNOWLEDGE_IDLE`), since each phx tab runs its own MCP process.

## Commands

```sh
k=knowledge/.venv/bin/python
$k -m phx_knowledge.cli index            # new or changed books (--force: everything)
$k -m phx_knowledge.cli books
$k -m phx_knowledge.cli search "como evitar write skew" -k 5
$k -m phx_knowledge.cli eval -v          # recall@5, MRR and latency on eval/questions.jsonl
$k -m unittest discover -s knowledge/tests
```

Every search the MCP serves is logged to `~/.cache/phoenix-a/knowledge/searches.jsonl` (query,
results, latency): raw material for the Evaluation Engine.

## Eval

`eval/questions.jsonl` holds day-to-day questions with the pages that answer them. `eval` fails
(exit 1) below 80% recall@5 or above 5 s p95, so run it after changing the chunking, the models or
the search. Add a question whenever a search misses something it should have found.

## Settings

| Variable | Default |
|---|---|
| `PHX_LIBRARY` | `library/` in the repo |
| `PHX_KNOWLEDGE_DIRS` | extra folders to index (PDF, Markdown), `:`-separated |
| `PHX_KNOWLEDGE_INDEX` | `~/.cache/phoenix-a/knowledge` |
| `PHX_EMBED_MODEL` | `intfloat/multilingual-e5-large` (changing it re-indexes everything) |
| `PHX_RERANK_MODEL` | `BAAI/bge-reranker-v2-m3-int8` |
| `PHX_KNOWLEDGE_IDLE` | `600` seconds |

Book titles and authors come from the PDF, or from `library/catalog.json` when the PDF has none.
