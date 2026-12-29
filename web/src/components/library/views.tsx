"use client";

import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { type ReactNode, useEffect } from "react";
import { LIBRARY } from "@/lib/library";

/** The address says which view is up: ?library, or ?book=…&p=… for a page of a book. */
const reading = (params: URLSearchParams) => params.has("library") || params.has("book");

const tab = "rounded px-3 py-0.5 text-dim hover:text-text aria-[current=page]:bg-selected aria-[current=page]:font-bold aria-[current=page]:text-white";

/** The learning page's two views in the same place. The study stays mounted, so coming back finds it as it was. */
export function Views({ study, library }: { study: ReactNode; library: ReactNode }) {
  const books = reading(useSearchParams());

  // Esc undoes one thing at a time: the library takes its own first (search, open book), then this.
  useEffect(() => {
    if (!books) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || document.querySelector("dialog[open]")) return;
      e.preventDefault();
      window.history.pushState(null, "", "/learning");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [books]);

  return (
    <>
      <nav aria-label="Visões do estudo" className="flex shrink-0 gap-1 border-b border-line px-3 py-1">
        <Link href="/learning" aria-current={books ? undefined : "page"} className={tab}>
          Estudo
        </Link>
        <Link href={LIBRARY} aria-current={books ? "page" : undefined} className={tab}>
          Livros
        </Link>
      </nav>
      <div className={books ? "hidden" : "flex min-h-0 flex-1 flex-col"}>{study}</div>
      {books && <div className="flex min-h-0 flex-1 flex-col">{library}</div>}
    </>
  );
}
