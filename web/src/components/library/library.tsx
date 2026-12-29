"use client";

import { useSearchParams } from "next/navigation";
import { useCallback, useEffect, useState } from "react";
import { type Book, bookHref, findBook, LIBRARY } from "@/lib/library";
import { AddBooks } from "./add-books";
import { Reader } from "./reader";
import { Search, useSearch } from "./search";
import { Shelf } from "./shelf";

const SAVED = "phx.library.pages";
/** The last page read of each book, kept in this browser. */
function savedPages(): Record<string, number> {
  try {
    return JSON.parse(localStorage.getItem(SAVED) ?? "{}");
  } catch {
    return {};
  }
}

/** The books of phx: the shelf, or one of them open. The address says which (?book=…&p=…), so a page can be linked. */
export function Library({ books }: { books: Book[] }) {
  const params = useSearchParams();
  const asked = params.get("book") ?? "";
  const book = findBook(books, asked);
  const page = book ? Math.min(book.pages, Math.max(1, Math.floor(Number(params.get("p"))) || 1)) : 1;
  const search = useSearch(book);
  const { query, setQuery, setEverywhere } = search;
  const [read, setRead] = useState<Record<string, number>>({});

  useEffect(() => {
    const pages = savedPages();
    if (book) {
      pages[book.slug] = page;
      localStorage.setItem(SAVED, JSON.stringify(pages));
    }
    setRead(pages);
  }, [book, page]);

  /** Another book is a step of the browser's history; turning pages is not. */
  const go = useCallback(
    (slug: string, p: number) => {
      const url = bookHref(slug, p);
      if (slug === book?.slug) window.history.replaceState(null, "", url);
      else {
        setEverywhere(true); // the results came from every book, and stay on the side
        window.history.pushState(null, "", url);
      }
    },
    [book, setEverywhere],
  );
  const open = (slug: string, p: number) => {
    go(slug, p);
    setEverywhere(false); // from the shelf, the search is about the book just opened
  };
  const close = useCallback(() => window.history.pushState(null, "", LIBRARY), []);

  // Esc undoes one thing at a time, before it leaves the page.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || document.querySelector("dialog[open]")) return;
      if (query) setQuery("");
      else if (book) close();
      else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [query, setQuery, book, close]);

  const box = <Search search={search} books={books} inside={book} onOpen={go} />;
  if (book) return <Reader key={book.slug} book={book} page={page} onPage={(p) => go(book.slug, p)} onClose={close} searching={query.trim().length > 1} search={box} />;
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
      <div className="mx-auto max-w-6xl">
        <div className="flex flex-wrap items-baseline gap-x-3">
          <h1 className="text-lg font-bold text-white">Biblioteca</h1>
          <p className="text-xs text-dim">
            {books.length} {books.length === 1 ? "livro" : "livros"} · {books.reduce((n, b) => n + b.pages, 0).toLocaleString("pt-BR")} páginas
          </p>
        </div>
        {asked && (
          <p role="alert" className="mt-2 text-yellow">
            Nenhum livro chamado “{asked}”.
          </p>
        )}
        <div className="mt-4 max-w-2xl">{box}</div>
        <AddBooks>{query.trim().length < 2 && <Shelf books={books} read={read} onOpen={open} />}</AddBooks>
      </div>
    </div>
  );
}
