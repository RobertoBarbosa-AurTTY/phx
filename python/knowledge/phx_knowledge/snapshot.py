"""The index's copy in git: library/index.sqlite.gz.

Embedding the books takes hours on a CPU, so it is done once: `index` writes a compressed copy of
the index next to the books, it is committed with them, and on another machine `restore` (run by
`phx setup books` before `index`) puts it in the cache. `index` then finds every book already there (books
are matched by slug and content hash, not by path) and only handles what changed.
"""

from __future__ import annotations

import gzip
import os
import shutil
import sqlite3
import tempfile
from pathlib import Path

from . import config


def _books(db_path: Path) -> set[tuple[str, str]]:
    """(slug, sha) of every book in an index; empty when the file is missing or not an index."""
    if not db_path.exists():
        return set()
    try:
        db = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
        try:
            return set(db.execute("SELECT slug, sha FROM docs").fetchall())
        finally:
            db.close()
    except sqlite3.Error:
        return set()


def export(db_path: Path | None = None, dest: Path | None = None) -> int:
    """Writes the index, compacted and gzipped, to dest. Returns the size in bytes."""
    db_path = db_path or config.DB_PATH
    dest = dest or config.SNAPSHOT_PATH
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        flat = Path(tmp) / "index.sqlite"
        db = sqlite3.connect(db_path)
        try:
            # VACUUM INTO reads through the WAL: the copy has every committed book, in one file.
            db.execute("VACUUM INTO ?", (str(flat),))
        finally:
            db.close()
        packed = Path(tmp) / dest.name
        # mtime=0 and no file name: the same index gives the same bytes, so git sees no change.
        with flat.open("rb") as src, packed.open("wb") as raw, gzip.GzipFile(fileobj=raw, mode="wb", filename="", mtime=0) as out:
            shutil.copyfileobj(src, out, 1 << 20)
        os.replace(packed, dest)
    return dest.stat().st_size


def restore(src: Path | None = None, db_path: Path | None = None) -> bool:
    """Puts the snapshot in the cache when it has everything the local index has and more.

    A local index that has a book the snapshot lacks (one indexed here and not exported yet, or a
    folder of PHX_KNOWLEDGE_DIRS) is kept: nothing indexed on this machine is thrown away.
    """
    src = src or config.SNAPSHOT_PATH
    db_path = db_path or config.DB_PATH
    if not src.exists():
        return False
    db_path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=db_path.parent) as tmp:
        flat = Path(tmp) / "index.sqlite"
        with gzip.open(src, "rb") as packed, flat.open("wb") as out:
            shutil.copyfileobj(packed, out, 1 << 20)
        theirs, ours = _books(flat), _books(db_path)
        if not theirs or not ours < theirs:
            return False
        for side in ("-wal", "-shm"):
            Path(f"{db_path}{side}").unlink(missing_ok=True)
        os.replace(flat, db_path)
    return True
