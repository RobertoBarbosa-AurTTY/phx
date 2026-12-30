"""Retrieval eval: questions whose answer is on known pages. A question passes when one of the
first k results starts on (or within one page of) a right page of the right book.

Measures recall@k, MRR (how high the first right hit is) and latency p50/p95.
"""

from __future__ import annotations

import json
import statistics
import time
from datetime import datetime, timezone
from pathlib import Path

from . import config
from .search import Searcher

# Minimums the search must keep: `eval` exits 1 below them, so a change that makes search worse is caught.
MIN_RECALL = 0.80
MAX_P95_MS = 5000


def load(path: str | Path) -> list[dict]:
    return [json.loads(line) for line in Path(path).read_text(encoding="utf-8").splitlines() if line.strip() and not line.startswith("//")]


def is_right(question: dict, slug: str, page: int, page_end: int) -> bool:
    if slug != question["book"]:
        return False
    return any(page - 1 <= p <= page_end + 1 for p in question["pages"])


def record(entry: dict) -> None:
    """One line per eval, read by the /learning panel."""
    with (config.INDEX_DIR / "evals.jsonl").open("a", encoding="utf-8") as f:
        f.write(json.dumps(entry, ensure_ascii=False) + "\n")


def run(path: str | Path, k: int = 5, rerank: bool = True, verbose: bool = False) -> bool:
    questions = load(path)
    s = Searcher()
    s.search("warm up", k=1, rerank=rerank)  # load the models outside the timing
    found, reciprocal, times, outcome = 0, [], [], []
    for q in questions:
        started = time.monotonic()
        hits = s.search(q["question"], k=k, rerank=rerank)
        times.append((time.monotonic() - started) * 1000)
        rank = next((n for n, h in enumerate(hits, 1) if is_right(q, h.slug, h.page, h.page_end)), None)
        found += rank is not None
        outcome.append({"book": q["book"], "pages": q["pages"], "ok": rank is not None})
        reciprocal.append(1 / rank if rank else 0.0)
        if verbose or rank is None:
            mark = f"#{rank}" if rank else "MISS"
            got = ", ".join(f"{h.slug}#p{h.page}" for h in hits[:3])
            print(f"{mark:5} {q['question']}\n      want {q['book']}#p{q['pages']} · got {got}")
    n = len(questions)
    recall = found / n
    mrr = sum(reciprocal) / n
    times.sort()
    p50 = statistics.median(times)
    p95 = times[min(n - 1, round(0.95 * (n - 1)))]
    print(f"\n{n} questions · recall@{k} {recall:.0%} · MRR {mrr:.2f} · latency p50 {p50:.0f} ms, p95 {p95:.0f} ms"
          f"{'' if rerank else ' · no rerank'}")
    if rerank:  # the search phx really uses: this is what its learning panel (/learning) maps
        record({"at": datetime.now(timezone.utc).isoformat(), "k": k, "recall": recall, "questions": outcome})
    ok = recall >= MIN_RECALL and p95 <= MAX_P95_MS
    print("PASS" if ok else f"FAIL (minimum recall {MIN_RECALL:.0%}, maximum p95 {MAX_P95_MS} ms)")
    return ok
