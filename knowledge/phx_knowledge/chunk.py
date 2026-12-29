"""Splits a document's pages into overlapping chunks of about CHUNK_WORDS words, each knowing its pages."""

from __future__ import annotations

from dataclasses import dataclass

from . import config


@dataclass
class Chunk:
    page: int  # first page (1-based)
    page_end: int  # last page the chunk reaches
    text: str


def chunk_pages(pages: list[str], size: int = config.CHUNK_WORDS, overlap: int = config.CHUNK_OVERLAP) -> list[Chunk]:
    """Chunks run across page breaks, so a paragraph that turns the page stays whole.

    Each word remembers its page; a chunk is cited by the page of its first word.
    """
    if overlap >= size:
        raise ValueError("overlap must be smaller than size")
    words: list[tuple[str, int]] = [(w, n) for n, text in enumerate(pages, 1) for w in text.split()]
    chunks: list[Chunk] = []
    step = size - overlap
    start = 0
    while start < len(words):
        piece = words[start : start + size]
        # A tail shorter than the overlap is already inside the previous chunk.
        if chunks and len(piece) <= overlap:
            break
        chunks.append(Chunk(page=piece[0][1], page_end=piece[-1][1], text=" ".join(w for w, _ in piece)))
        start += step
    return chunks
