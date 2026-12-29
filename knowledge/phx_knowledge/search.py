"""Hybrid search: words (BM25 over FTS5) and meaning (embeddings) each pick candidates, reciprocal
rank fusion merges the two lists, and a cross-encoder reads each candidate next to the question
to give the final order."""

from __future__ import annotations

import json
import re
import sqlite3
import time
from dataclasses import asdict, dataclass

import numpy as np

from . import config, models, store, tuning

CANDIDATES = 50  # from each half
RERANK = 24  # fused candidates the cross-encoder reads
RRF_K = 60


@dataclass
class Hit:
    slug: str
    title: str
    author: str
    page: int
    page_end: int
    text: str
    score: float

    @property
    def ref(self) -> str:
        return f"library:{self.slug}#p{self.page}"


def fts_query(text: str) -> str:
    """Any of the words, each quoted so FTS5 syntax in the question cannot break the query."""
    words = {w.lower() for w in re.findall(r"\w+", text) if len(w) >= 3}
    return " OR ".join(f'"{w}"' for w in sorted(words))


def rrf(*rankings: list[int], k: int = RRF_K, weights: tuple[float, ...] | None = None) -> list[int]:
    """Reciprocal rank fusion: an id high in either list, or present in both, comes first."""
    score: dict[int, float] = {}
    for n, ranking in enumerate(rankings):
        weight = weights[n] if weights else 1.0
        for rank, item in enumerate(ranking):
            score[item] = score.get(item, 0.0) + weight / (k + rank + 1)
    return sorted(score, key=lambda i: (-score[i], i))


class Searcher:
    def __init__(self, db: sqlite3.Connection | None = None):
        self.db = db or store.connect()
        self._stamp: tuple[int, int] | None = None
        self._ids = np.zeros(0, dtype=np.int64)
        self._matrix = np.zeros((0, 0), dtype=np.float32)

    def _vectors(self) -> tuple[np.ndarray, np.ndarray]:
        row = self.db.execute("SELECT count(*) AS n, coalesce(max(id), 0) AS m FROM chunks").fetchone()
        stamp = (row["n"], row["m"])
        if stamp != self._stamp:
            self._ids, self._matrix = store.load_vectors(self.db)
            self._stamp = stamp
        return self._ids, self._matrix

    def _doc_filter(self, book: str | None) -> set[int] | None:
        if not book:
            return None
        like = f"%{book.lower()}%"
        rows = self.db.execute("SELECT id FROM docs WHERE lower(slug) LIKE ? OR lower(title) LIKE ?", (like, like)).fetchall()
        return {r["id"] for r in rows}

    def lexical(self, query: str, docs: set[int] | None) -> list[int]:
        q = fts_query(query)
        if not q:
            return []
        rows = self.db.execute(
            "SELECT c.id, c.doc_id FROM chunks_fts f JOIN chunks c ON c.id = f.rowid WHERE chunks_fts MATCH ? ORDER BY bm25(chunks_fts) LIMIT ?",
            (q, CANDIDATES * 4 if docs else CANDIDATES),
        ).fetchall()
        return [r["id"] for r in rows if docs is None or r["doc_id"] in docs][:CANDIDATES]

    def semantic(self, query: str, docs: set[int] | None) -> list[int]:
        ids, matrix = self._vectors()
        if not len(ids):
            return []
        scores = matrix @ tuning.active().query(models.embed_query(query))
        if docs is not None:
            allowed = {r["id"] for r in self.db.execute(f"SELECT id FROM chunks WHERE doc_id IN ({','.join('?' * len(docs))})", tuple(docs))}
            scores = np.where(np.isin(ids, list(allowed)), scores, -np.inf)
        top = np.argsort(-scores)[:CANDIDATES]
        return [int(ids[i]) for i in top if np.isfinite(scores[i])]

    def search(self, query: str, k: int = 5, book: str | None = None, rerank: bool = True) -> list[Hit]:
        docs = self._doc_filter(book)
        if docs is not None and not docs:
            return []
        weight = tuning.active().weight
        fused = rrf(self.lexical(query, docs), self.semantic(query, docs), weights=(1 - weight, weight))[:RERANK]
        if not fused:
            return []
        rows = {
            r["id"]: r
            for r in self.db.execute(
                f"SELECT c.id, c.page, c.page_end, c.text, d.slug, d.title, d.author FROM chunks c JOIN docs d ON d.id = c.doc_id WHERE c.id IN ({','.join('?' * len(fused))})",
                fused,
            )
        }
        ordered = [rows[i] for i in fused if i in rows]
        if rerank:
            scores = models.rerank(query, [r["text"] for r in ordered])
        else:
            scores = [1.0 / (RRF_K + n + 1) for n in range(len(ordered))]
        ranked = sorted(zip(ordered, scores), key=lambda p: -p[1])
        hits: list[Hit] = []
        for r, s in ranked:
            # Overlapping chunks of the same spot say the same thing twice: keep the best one.
            if any(h.slug == r["slug"] and abs(h.page - r["page"]) <= 1 for h in hits):
                continue
            hits.append(Hit(r["slug"], r["title"], r["author"], r["page"], r["page_end"], r["text"], s))
            if len(hits) == k:
                break
        return hits

    def books(self) -> list[sqlite3.Row]:
        return self.db.execute("SELECT slug, title, author, pages FROM docs ORDER BY title").fetchall()

    def pages(self, book: str, start: int, end: int) -> tuple[sqlite3.Row | None, list[sqlite3.Row]]:
        doc = self.db.execute(
            "SELECT id, slug, title, pages FROM docs WHERE slug = ? OR lower(title) LIKE ? ORDER BY slug = ? DESC LIMIT 1",
            (book, f"%{book.lower()}%", book),
        ).fetchone()
        if not doc:
            return None, []
        rows = self.db.execute("SELECT page, text FROM pages WHERE doc_id = ? AND page BETWEEN ? AND ? ORDER BY page", (doc["id"], start, end)).fetchall()
        return doc, rows


def log_search(query: str, book: str | None, hits: list[Hit], ms: float) -> None:
    """One line per search, for the Evaluation Engine later: what was asked, what came back, how fast."""
    try:
        config.TRACE_PATH.parent.mkdir(parents=True, exist_ok=True)
        line = {
            "ts": time.strftime("%Y-%m-%dT%H:%M:%S"),
            "query": query,
            "book": book,
            "ms": round(ms),
            "hits": [{"ref": h.ref, "score": round(h.score, 4)} for h in hits],
        }
        with config.TRACE_PATH.open("a", encoding="utf-8") as f:
            f.write(json.dumps(line, ensure_ascii=False) + "\n")
    except OSError:
        pass


def hit_dict(h: Hit) -> dict:
    return {**asdict(h), "ref": h.ref}
