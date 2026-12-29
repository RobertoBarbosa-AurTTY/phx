"""The two models, loaded on first use and freed after IDLE_UNLOAD_S idle seconds.

Each phx tab starts its own MCP process, so a model kept forever would cost ~3 GB per open tab.
"""

from __future__ import annotations

import threading
import time
from collections.abc import Iterable

import numpy as np

from . import config

_lock = threading.Lock()
_embedder = None
_reranker = None
_last_used = 0.0
_timer: threading.Timer | None = None


def _touch() -> None:
    global _last_used, _timer
    _last_used = time.monotonic()
    if config.IDLE_UNLOAD_S <= 0:
        return
    if _timer is None or not _timer.is_alive():
        _timer = threading.Timer(config.IDLE_UNLOAD_S, _maybe_unload)
        _timer.daemon = True
        _timer.start()


def _maybe_unload() -> None:
    global _embedder, _reranker, _timer
    with _lock:
        idle = time.monotonic() - _last_used
        if idle >= config.IDLE_UNLOAD_S:
            _embedder = None
            _reranker = None
            _timer = None
            return
    _timer = threading.Timer(config.IDLE_UNLOAD_S - idle, _maybe_unload)
    _timer.daemon = True
    _timer.start()


def embedder():
    global _embedder
    with _lock:
        if _embedder is None:
            from fastembed import TextEmbedding

            _embedder = TextEmbedding(config.EMBED_MODEL, cache_dir=str(config.MODELS_DIR))
        _touch()
        return _embedder


def reranker():
    global _reranker
    with _lock:
        if _reranker is None:
            from fastembed.rerank.cross_encoder import TextCrossEncoder

            _reranker = TextCrossEncoder(config.RERANK_MODEL, cache_dir=str(config.MODELS_DIR))
        _touch()
        return _reranker


# e5 models were trained with these prefixes; fastembed does not add them.
def _normalize(vectors: Iterable[np.ndarray]) -> np.ndarray:
    m = np.stack(list(vectors)).astype(np.float32)
    return m / np.maximum(np.linalg.norm(m, axis=1, keepdims=True), 1e-12)


def embed_passages(texts: list[str], batch_size: int = 16) -> np.ndarray:
    return _normalize(embedder().embed([f"passage: {t}" for t in texts], batch_size=batch_size))


def embed_query(text: str) -> np.ndarray:
    return _normalize(embedder().embed([f"query: {text}"]))[0]


def rerank(query: str, texts: list[str]) -> list[float]:
    return [float(s) for s in reranker().rerank(query, texts, batch_size=16)]
