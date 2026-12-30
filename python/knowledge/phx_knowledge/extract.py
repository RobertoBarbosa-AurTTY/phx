"""From files to pages of text. A PDF page is a page; a Markdown file is a single page."""

from __future__ import annotations

import hashlib
import json
import re
from dataclasses import dataclass
from pathlib import Path

from . import config


@dataclass
class Document:
    path: Path
    title: str
    author: str
    pages: list[str]  # pages[0] is page 1


def file_sha(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def catalog(folder: Path) -> dict[str, dict[str, str]]:
    """library/catalog.json: {"file.pdf": {"title": ..., "author": ...}}, for books whose PDF has no metadata."""
    try:
        return json.loads((folder / "catalog.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def pretty_name(path: Path) -> str:
    return re.sub(r"[-_]+", " ", path.stem).strip().title()


def clean(text: str) -> str:
    """Joins words hyphenated at the end of a line and drops the carriage returns PDFs carry."""
    text = text.replace("\r\n", "\n").replace("\r", "\n").replace("\u00ad", "")
    text = re.sub(r"(\w)-\n(\w)", r"\1\2", text)
    text = re.sub(r"[ \t]+\n", "\n", text)
    return re.sub(r"\n{3,}", "\n\n", text).strip()


def read_pdf(path: Path) -> tuple[list[str], dict[str, str]]:
    import pypdfium2 as pdfium

    pdf = pdfium.PdfDocument(str(path))
    try:
        meta = pdf.get_metadata_dict()
        pages = []
        for i in range(len(pdf)):
            page = pdf[i]
            textpage = page.get_textpage()
            pages.append(clean(textpage.get_text_range()))
            textpage.close()
            page.close()
        return pages, {"title": (meta.get("Title") or "").strip(), "author": (meta.get("Author") or "").strip()}
    finally:
        pdf.close()


def read_document(path: Path, info: dict[str, str] | None = None) -> Document:
    info = info or {}
    if path.suffix.lower() == ".pdf":
        pages, meta = read_pdf(path)
    else:
        text = path.read_text(encoding="utf-8", errors="replace")
        heading = re.search(r"^#\s+(.+)$", text, re.M)
        pages, meta = [clean(text)], {"title": heading.group(1).strip() if heading else "", "author": ""}
    bad = {"", "untitled", "(anonymous)", "anonymous"}
    title = info.get("title") or (meta["title"] if meta["title"].lower() not in bad else "") or pretty_name(path)
    author = info.get("author") or (meta["author"] if meta["author"].lower() not in bad else "")
    return Document(path=path, title=title, author=author, pages=pages)


def source_files() -> list[tuple[Path, dict[str, str]]]:
    """Every file to index, with its catalog entry (empty when it has none)."""
    out: list[tuple[Path, dict[str, str]]] = []
    for folder in [config.LIBRARY, *config.EXTRA_DIRS]:
        if not folder.is_dir():
            continue
        cat = catalog(folder)
        for path in sorted(folder.rglob("*")):
            if path.is_file() and path.suffix.lower() in config.SUFFIXES and not any(p.startswith(".") for p in path.relative_to(folder).parts):
                out.append((path, cat.get(path.name, {})))
    return out
