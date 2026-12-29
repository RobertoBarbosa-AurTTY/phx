"""Command line: `python -m phx_knowledge.cli index|search|books|eval|export|restore|serve`."""

from __future__ import annotations

import argparse
import json
import sys
import time

from . import config


def cmd_index(args: argparse.Namespace) -> None:
    from .index import update

    started = time.monotonic()
    stats = update(force=args.force)
    print(f"{stats['indexed']} indexed, {stats['skipped']} unchanged, {stats['removed']} removed, "
          f"{stats['chunks']} new chunks in {time.monotonic() - started:.0f}s · {config.DB_PATH}")
    if (stats["indexed"] or stats["removed"]) and not args.no_snapshot:
        cmd_export(args)


def cmd_export(_: argparse.Namespace) -> None:
    from .snapshot import export

    size = export()
    print(f"snapshot: {config.SNAPSHOT_PATH} ({size / 2**20:.1f} MiB): commit it so other machines skip indexing")


def cmd_restore(_: argparse.Namespace) -> None:
    from .snapshot import restore

    if restore():
        print(f"restored the index from {config.SNAPSHOT_PATH}")


def cmd_search(args: argparse.Namespace) -> None:
    from .search import Searcher, hit_dict

    s = Searcher()
    started = time.monotonic()
    hits = s.search(args.query, k=args.k, book=args.book, rerank=not args.no_rerank)
    ms = (time.monotonic() - started) * 1000
    if args.json:
        print(json.dumps([hit_dict(h) for h in hits], ensure_ascii=False, indent=2))
        return
    for n, h in enumerate(hits, 1):
        print(f"[{n}] {h.ref} · {h.title} p.{h.page} · {h.score:.3f}\n    {h.text[:240]}…\n")
    print(f"{ms:.0f} ms")


def cmd_books(_: argparse.Namespace) -> None:
    from .search import Searcher

    for r in Searcher().books():
        print(f"{r['slug']:45} {r['pages']:5} p.  {r['title']}")


def cmd_eval(args: argparse.Namespace) -> None:
    from .evaluate import run

    sys.exit(0 if run(args.questions, k=args.k, rerank=not args.no_rerank, verbose=args.verbose) else 1)


def cmd_serve(_: argparse.Namespace) -> None:
    from .server import main

    main()


def main() -> None:
    p = argparse.ArgumentParser(prog="phx-knowledge", description="Knowledge Engine of Phoenix A")
    sub = p.add_subparsers(required=True)

    i = sub.add_parser("index", help="index new or changed books")
    i.add_argument("--force", action="store_true", help="index everything again")
    i.add_argument("--no-snapshot", action="store_true", help="do not update library/index.sqlite.gz")
    i.set_defaults(fn=cmd_index)

    s = sub.add_parser("search", help="search the books")
    s.add_argument("query")
    s.add_argument("-k", type=int, default=5)
    s.add_argument("--book")
    s.add_argument("--no-rerank", action="store_true")
    s.add_argument("--json", action="store_true")
    s.set_defaults(fn=cmd_search)

    b = sub.add_parser("books", help="list the indexed books")
    b.set_defaults(fn=cmd_books)

    e = sub.add_parser("eval", help="measure the search against questions with known pages")
    e.add_argument("--questions", default=str(config.REPO / "knowledge" / "eval" / "questions.jsonl"))
    e.add_argument("-k", type=int, default=5)
    e.add_argument("--no-rerank", action="store_true")
    e.add_argument("-v", "--verbose", action="store_true")
    e.set_defaults(fn=cmd_eval)

    x = sub.add_parser("export", help="write the index to library/index.sqlite.gz (to commit)")
    x.set_defaults(fn=cmd_export)

    r = sub.add_parser("restore", help="take library/index.sqlite.gz when it has more than the local index")
    r.set_defaults(fn=cmd_restore)

    v = sub.add_parser("serve", help="run the MCP server on stdio")
    v.set_defaults(fn=cmd_serve)

    args = p.parse_args()
    args.fn(args)


if __name__ == "__main__":
    main()
