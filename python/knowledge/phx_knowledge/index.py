"""Builds and updates the index. Incremental: a file whose content did not change is skipped,
a changed one is indexed again, and a removed one leaves the index."""

from __future__ import annotations

import sqlite3
import sys
import time
from collections.abc import Callable
from pathlib import Path

from . import config, models, store
from .chunk import chunk_pages
from .extract import file_sha, read_document, source_files

Log = Callable[[str], None]


def _say(msg: str) -> None:
    print(msg, file=sys.stderr, flush=True)


def _remove(db: sqlite3.Connection, doc_id: int) -> None:
    db.execute("DELETE FROM chunks WHERE doc_id = ?", (doc_id,))
    db.execute("DELETE FROM pages WHERE doc_id = ?", (doc_id,))
    db.execute("DELETE FROM docs WHERE id = ?", (doc_id,))


def index_file(db: sqlite3.Connection, path: Path, info: dict[str, str], sha: str, log: Log = _say) -> int:
    doc = read_document(path, info)
    chunks = chunk_pages(doc.pages)
    old = db.execute("SELECT id FROM docs WHERE path = ? OR slug = ?", (str(path), path.stem)).fetchall()
    for row in old:
        _remove(db, row["id"])
    cur = db.execute(
        "INSERT INTO docs(slug, path, title, author, sha, pages) VALUES (?, ?, ?, ?, ?, ?)",
        (path.stem, str(path), doc.title, doc.author, sha, len(doc.pages)),
    )
    doc_id = cur.lastrowid
    db.executemany("INSERT INTO pages(doc_id, page, text) VALUES (?, ?, ?)", [(doc_id, n, t) for n, t in enumerate(doc.pages, 1)])
    started = time.monotonic()
    batch = 64
    for i in range(0, len(chunks), batch):
        part = chunks[i : i + batch]
        # The title goes into the embedding, so "the patterns book" pulls that book's passages up.
        vectors = models.embed_passages([f"{doc.title}\n{c.text}" for c in part])
        db.executemany(
            "INSERT INTO chunks(doc_id, page, page_end, text, vec) VALUES (?, ?, ?, ?, ?)",
            [(doc_id, c.page, c.page_end, c.text, store.to_blob(v)) for c, v in zip(part, vectors)],
        )
        done = min(i + batch, len(chunks))
        rate = done / max(time.monotonic() - started, 1e-6)
        log(f"  {doc.title}: {done}/{len(chunks)} chunks ({rate:.1f}/s)")
    db.commit()
    return len(chunks)


def update(db: sqlite3.Connection | None = None, log: Log = _say, force: bool = False) -> dict[str, int]:
    db = db or store.connect()
    model = store.get_meta(db, "embed_model")
    if model and model != config.EMBED_MODEL:
        log(f"embedding model changed ({model} → {config.EMBED_MODEL}): indexing everything again")
        force = True
    files = source_files()
    # A book is known by its slug and content, not by where it sits: an index copied from another
    # machine (library/index.sqlite.gz) is reused as is, only the stored path is brought up to date.
    seen: set[str] = set()
    stats = {"indexed": 0, "skipped": 0, "removed": 0, "chunks": 0}
    for path, info in files:
        seen.add(path.stem)
        sha = file_sha(path)
        row = db.execute("SELECT id, path, sha, title FROM docs WHERE slug = ?", (path.stem,)).fetchone()
        if row and row["sha"] == sha and not force and (not info.get("title") or info["title"] == row["title"]):
            if row["path"] != str(path):
                db.execute("UPDATE docs SET path = ? WHERE id = ?", (str(path), row["id"]))
            stats["skipped"] += 1
            continue
        log(f"indexing {path.name}")
        stats["chunks"] += index_file(db, path, info, sha, log)
        stats["indexed"] += 1
    for row in db.execute("SELECT id, slug, path FROM docs").fetchall():
        if row["slug"] not in seen:
            log(f"removing {Path(row['path']).name} (file is gone)")
            _remove(db, row["id"])
            stats["removed"] += 1
    store.set_meta(db, "embed_model", config.EMBED_MODEL)
    db.commit()
    return stats
