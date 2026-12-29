/** Actions of the book reader overlay (overlays/reader.ts): open, turn pages, scroll, mention. */
import { libraryBook, libraryBooks } from "../../lib/knowledge.js";
import type { Ctl } from "../app/controller.js";
import type { InkKey, Overlay } from "../app/types.js";
import * as ed from "../editor.js";
import { readerLayout, readerMaxScroll, shownPages } from "../overlays/reader.js";

type Reader = Extract<Overlay, { kind: "reader" }>;

/** Opens a book at a page, or the list of books when no slug is given (or it is unknown). */
export function openReader(ctl: Ctl, slug?: string, page = 1): void {
  const book = slug ? libraryBook(slug) : undefined;
  if (slug && !book) ctl.core.notice(`"${slug}" is not in the library index`);
  if (!libraryBooks().length) return ctl.core.notice("the library is empty: run knowledge/setup.sh");
  if (!book) return ctl.view.setOverlay({ kind: "reader", page: 1, scroll: 0, index: 0 });
  ctl.view.setOverlay({ kind: "reader", slug: book.slug, page: Math.max(1, Math.min(book.pages, page)), scroll: 0, index: 0 });
}

/** `/library`, `/library <slug or part of the title> [page]`. */
export function libraryCommand(ctl: Ctl, arg: string): void {
  const m = arg.trim().match(/^(.*?)(?:\s+(?:p\.?\s*)?(\d+))?$/);
  const query = (m?.[1] ?? "").trim().toLowerCase();
  const page = m?.[2] ? Number(m[2]) : 1;
  if (!query) return openReader(ctl);
  const book = libraryBooks().find((b) => b.slug === query) ?? libraryBooks().find((b) => b.slug.includes(query) || b.title.toLowerCase().includes(query));
  openReader(ctl, book?.slug ?? query, page);
}

export function turnPage(ctl: Ctl, o: Reader, delta: number): void {
  const book = o.slug ? libraryBook(o.slug) : undefined;
  if (!book) return;
  const page = Math.max(1, Math.min(book.pages, o.page + delta));
  if (page !== o.page) ctl.view.setOverlay({ ...o, page, scroll: 0 });
}

/** Puts the citation of the pages on screen (one, or two in a spread) in the input, so the next message can ask about them. */
export function mentionPage(ctl: Ctl, o: Reader, count = 1): void {
  if (!o.slug) return;
  const { view } = ctl;
  const total = libraryBook(o.slug)?.pages ?? o.page;
  const refs = Array.from({ length: Math.max(1, count) }, (_, i) => o.page + i)
    .filter((p) => p <= total)
    .map((p) => `library:${o.slug}#p${p}`)
    .join(" ");
  view.setOverlay(null);
  view.setFocus("input");
  view.setEditor((e) => ed.insert(e, `${e.value && !/\s$/.test(e.value) ? " " : ""}${refs} `));
}

export function readerKeys(ctl: Ctl, o: Reader, input: string, key: InkKey, geometry: { chatOuterW: number; chatH: number }): void {
  const { setOverlay } = ctl.view;
  if (!o.slug) {
    const books = libraryBooks();
    if (key.upArrow || input === "k") return setOverlay({ ...o, index: Math.max(0, o.index - 1) });
    if (key.downArrow || input === "j") return setOverlay({ ...o, index: Math.min(books.length - 1, o.index + 1) });
    if (key.return) {
      const book = books[o.index];
      if (book) setOverlay({ kind: "reader", slug: book.slug, page: 1, scroll: 0, index: o.index });
    }
    return;
  }
  const layout = readerLayout(geometry.chatOuterW, geometry.chatH);
  const max = readerMaxScroll(o, geometry.chatOuterW, geometry.chatH);
  const half = Math.max(1, Math.floor(layout.room / 2));
  if (key.leftArrow || input === "h" || key.pageUp) return turnPage(ctl, o, -layout.step);
  if (key.rightArrow || input === "l" || key.pageDown || input === " ") return turnPage(ctl, o, layout.step);
  // ↑↓ read on: they scroll while there is text out of view, then turn the page(s). Going back
  // lands at the end of the previous ones, as if the text were one long scroll.
  if (key.upArrow || input === "k") {
    if (Math.min(max, o.scroll) > 0) return setOverlay({ ...o, scroll: Math.min(max, o.scroll) - 1 });
    const page = Math.max(1, o.page - layout.step);
    if (page === o.page) return;
    return setOverlay({ ...o, page, scroll: readerMaxScroll({ ...o, page }, geometry.chatOuterW, geometry.chatH) });
  }
  if (key.downArrow || input === "j") {
    if (o.scroll < max) return setOverlay({ ...o, scroll: o.scroll + 1 });
    return turnPage(ctl, o, layout.step);
  }
  if (input === "u") return setOverlay({ ...o, scroll: Math.max(0, Math.min(max, o.scroll) - half) });
  if (input === "d") return setOverlay({ ...o, scroll: Math.min(max, o.scroll + half) });
  if (input === "@" || input === "m" || key.return) return mentionPage(ctl, o, shownPages(o, layout).length);
  if (input === "b") {
    const index = Math.max(0, libraryBooks().findIndex((b) => b.slug === o.slug));
    return setOverlay({ kind: "reader", page: 1, scroll: 0, index });
  }
}
