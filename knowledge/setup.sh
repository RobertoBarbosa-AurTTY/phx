#!/usr/bin/env bash
# Installs the Knowledge Engine on this machine and indexes the books in library/.
# Safe to run again: it only installs what is missing and indexes new or changed books.
#
# Needs Python 3.11+ (python3 -m venv). Downloads ~3 GB of models on the first run
# (to ~/.cache/phoenix-a/knowledge/models). Indexing takes a while on CPU (about a minute per 60
# chunks), so it happens once: the index is saved to library/index.sqlite.gz, which you commit, and
# other machines restore it; later runs only handle what changed.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
venv="$here/.venv"

if [ ! -x "$venv/bin/python" ]; then
  echo "creating $venv"
  python3 -m venv "$venv"
fi
"$venv/bin/python" -m pip install --quiet --upgrade pip
"$venv/bin/python" -m pip install --quiet -e "$here"

"$venv/bin/python" -m unittest discover -s "$here/tests" -q
# The index made on another machine travels in git (library/index.sqlite.gz): take it first, so
# only books that changed since are embedded here.
"$venv/bin/python" -m phx_knowledge.cli restore
"$venv/bin/python" -m phx_knowledge.cli index
echo "done: phx starts the library MCP in new sessions; /library opens the reader."
