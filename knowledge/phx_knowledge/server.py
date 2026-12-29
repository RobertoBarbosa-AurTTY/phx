"""MCP server (stdio) that phx starts in each Claude session when the index exists.

All three tools only read the local index: nothing leaves the machine, so phx allows them
without a permission card.
"""

from __future__ import annotations

import threading
import time

from mcp.server.mcpserver import MCPServer

from .search import Searcher, log_search

INSTRUCTIONS = (
    "The user's own technical books (software design, JavaScript/TypeScript, data systems), indexed by page. "
    "Use them only when the user asks for the books, or a study plan step lists pages to read. "
    "Cite every passage you use as library:<slug>#p<page> "
    "(exactly as the results write it): phx turns that into a link that opens the page in its reader."
)

server = MCPServer("library", instructions=INSTRUCTIONS, log_level="WARNING")
_searcher: Searcher | None = None
# One connection for all calls: one call at a time.
_lock = threading.Lock()


def searcher() -> Searcher:
    global _searcher
    if _searcher is None:
        _searcher = Searcher()
    return _searcher


@server.tool()
def library_search(query: str, k: int = 5, book: str | None = None) -> str:
    """Searches the user's books by meaning and by words, and returns the best passages with book and page.

    The books are mostly in English. Query with the English technical name of the concept, even when
    the user describes a problem in Portuguese without naming it: "singleton pattern" finds what
    "only one database connection in the whole app" misses. Not the user's variable names.
    If you cannot tell the concept, or the results are off, search again with the problem described
    or with another candidate name.
    `book` narrows to one book (part of its title or slug, see library_books). `k` is 1–10.
    The first call of a session loads the models and takes a few seconds.
    """
    started = time.monotonic()
    k = max(1, min(10, int(k)))
    with _lock:
        hits = searcher().search(query, k=k, book=book)
    log_search(query, book, hits, (time.monotonic() - started) * 1000)
    if not hits:
        return "No passage found. Try other words for the concept, or a broader query."
    out = []
    for n, h in enumerate(hits, 1):
        pages = f"p. {h.page}" if h.page == h.page_end else f"p. {h.page}–{h.page_end}"
        out.append(f"[{n}] {h.ref} · {h.title}{f' ({h.author})' if h.author else ''} · {pages} · relevance {h.score:.2f}\n{h.text}")
    return "\n\n".join(out) + "\n\nCite as library:<slug>#p<page>. Use library_read for the surrounding pages."


@server.tool()
def library_books() -> str:
    """Lists the books in the library: slug, title, author and number of pages."""
    with _lock:
        rows = searcher().books()
    if not rows:
        return "The library is empty or not indexed yet (run knowledge/setup.sh)."
    return "\n".join(f"- {r['slug']} · {r['title']}{f' ({r['author']})' if r['author'] else ''} · {r['pages']} pages" for r in rows)


@server.tool()
def library_read(book: str, page: int, count: int = 2) -> str:
    """Reads whole pages of a book (PDF page numbers, as in the citations), up to 4 at a time.

    Use it after library_search when a passage needs its context: the full example, the rest of the argument.
    """
    count = max(1, min(4, int(count)))
    with _lock:
        doc, rows = searcher().pages(book, int(page), int(page) + count - 1)
    if doc is None:
        return f"No book matches '{book}'. See library_books."
    if not rows:
        return f"{doc['title']} has pages 1–{doc['pages']}."
    return "\n\n".join(f"--- library:{doc['slug']}#p{r['page']} · {doc['title']} · page {r['page']}/{doc['pages']} ---\n{r['text']}" for r in rows)


def main() -> None:
    server.run("stdio")


if __name__ == "__main__":
    main()
