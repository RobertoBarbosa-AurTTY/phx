"""Where things are and which models run. Every path can be overridden from the environment."""

from __future__ import annotations

import os
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]


def _path(env: str, default: Path) -> Path:
    value = os.environ.get(env)
    return Path(value).expanduser() if value else default


# The books: library/ at the root of the phx repo (versioned with it).
LIBRARY = _path("PHX_LIBRARY", REPO / "library")
# Other folders to index too (PDF and Markdown), separated by ":".
EXTRA_DIRS = [Path(p).expanduser() for p in os.environ.get("PHX_KNOWLEDGE_DIRS", "").split(":") if p]

# The index lives in the cache; a compressed copy of it travels with the books through git
# (snapshot.py), so a new machine restores it instead of indexing everything again.
_cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
INDEX_DIR = _path("PHX_KNOWLEDGE_INDEX", _cache / "phoenix-a" / "knowledge")
DB_PATH = INDEX_DIR / "index.sqlite"
MODELS_DIR = INDEX_DIR / "models"
TRACE_PATH = INDEX_DIR / "searches.jsonl"
SNAPSHOT_PATH = _path("PHX_KNOWLEDGE_SNAPSHOT", LIBRARY / "index.sqlite.gz")

# Multilingual on both ends: questions in Portuguese find passages of books in English.
EMBED_MODEL = os.environ.get("PHX_EMBED_MODEL", "intfloat/multilingual-e5-large")
RERANK_MODEL = os.environ.get("PHX_RERANK_MODEL", "BAAI/bge-reranker-v2-m3-int8")

# Chunks: about a third of a page of a technical book, overlapping so an idea cut in two still matches.
CHUNK_WORDS = 220
CHUNK_OVERLAP = 50

# Free the models (about 3 GB) after this many idle seconds; the next search loads them again.
IDLE_UNLOAD_S = int(os.environ.get("PHX_KNOWLEDGE_IDLE", "600"))

SUFFIXES = {".pdf", ".md"}
