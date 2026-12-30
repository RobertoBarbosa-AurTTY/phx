import { Link, push, useSearchParams } from "@/lib/router";
import { type ReactNode, useEffect } from "react";
import { LIBRARY } from "@/lib/library";

/** The address says which view is up: ?library, or ?book=…&p=… for a page of a book. */
const reading = (params: URLSearchParams) => params.has("library") || params.has("book");

const tab = "rounded px-3 py-0.5 text-dim hover:text-text aria-[current=page]:bg-selected aria-[current=page]:font-bold aria-[current=page]:text-white";

/** The memory page's two views in the same place. The map stays mounted, so coming back finds it as it was. */
export function Views({ map, library }: { map: ReactNode; library: ReactNode }) {
  const books = reading(useSearchParams());

  // Esc undoes one thing at a time: the library takes its own first (search, open book), then this.
  useEffect(() => {
    if (!books) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || document.querySelector("dialog[open]")) return;
      e.preventDefault();
      push("/memory");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [books]);

  return (
    <>
      <nav aria-label="Visões da memória" className="flex shrink-0 gap-1 border-b border-line px-3 py-1">
        <Link href="/memory" aria-current={books ? undefined : "page"} className={tab}>
          Mapa
        </Link>
        <Link href={LIBRARY} aria-current={books ? "page" : undefined} className={tab}>
          Livros
        </Link>
      </nav>
      <div className={books ? "hidden" : "flex min-h-0 flex-1 flex-col"}>{map}</div>
      {books && <div className="flex min-h-0 flex-1 flex-col">{library}</div>}
    </>
  );
}
