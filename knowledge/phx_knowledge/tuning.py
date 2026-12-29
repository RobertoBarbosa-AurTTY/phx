"""The search as tuned in the lab of phx-web (/lab): how much meaning weighs against words, and a small
trained change to the question's vector (q + (q V) U, a low-rank adapter; the book vectors stay as they are).

One file beside the index, written by the lab. Without it, or if it was made for another model, the
search is the original one. Read again when it changes, so open tabs follow it without a restart.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

import numpy as np

from . import config

PATH = config.INDEX_DIR / "tuning.npz"


@dataclass(frozen=True)
class Tuning:
    weight: float = 0.5  # of meaning; words get the rest
    up: np.ndarray | None = None
    down: np.ndarray | None = None

    def query(self, q: np.ndarray) -> np.ndarray:
        """One vector or many (rows), normalized."""
        if self.up is None or self.down is None:
            return q
        moved = q + (q @ self.down) @ self.up
        return moved / np.maximum(np.linalg.norm(moved, axis=-1, keepdims=True), 1e-12)


ORIGINAL = Tuning()
_seen: tuple[tuple[int, int] | None, Tuning] = (None, ORIGINAL)


def load(path: Path) -> Tuning:
    with np.load(path, allow_pickle=False) as f:
        if str(f["model"]) != config.EMBED_MODEL:
            return ORIGINAL
        trained = "up" in f.files
        return Tuning(float(f["weight"]), f["up"] if trained else None, f["down"] if trained else None)


def active() -> Tuning:
    global _seen
    try:
        info = PATH.stat()
        stamp = (info.st_mtime_ns, info.st_size)
        if stamp != _seen[0]:
            _seen = (stamp, load(PATH))
        return _seen[1]
    except (OSError, ValueError, KeyError):
        return ORIGINAL  # no file, or a broken one: a search must not fail because of the lab
