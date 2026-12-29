/**
 * The book reader: the library (knowledge/, read from its index) full screen, so the user reads
 * what Claude cited without leaving phx. While it is open the screen (app/screen.ts) drops the
 * sidebar, the input and the logs and gives it every row between the tabs and the status bar.
 *
 * A wide terminal shows two pages side by side, like an open book: `page` is the left one and the
 * arrows turn two at a time. A narrow one shows a single page. Without a book it lists them.
 */
import { libraryBook, libraryBooks, libraryPage } from "../../lib/knowledge.js";
import { type Row, type Seg, blankRow, fit, segsWidth, wrapSegs } from "../../text/segments.js";
import { boxRows, listRows } from "../chrome.js";
import type { Overlay } from "../app/types.js";
import type { OverlayContext } from "./context.js";

type Reader = Extract<Overlay, { kind: "reader" }>;

/** The gutter between two pages: "  │  ". */
const GUTTER = 5;
/** A page column never gets wider than this: longer lines are tiring to read. */
const MAX_COL = 96;
/** Below this, two columns are too cramped and a single page is shown. */
const MIN_SPREAD_COL = 56;
/** Rows around the text: the header, its rule, the page numbers, a blank and the footer. */
const CHROME_ROWS = 5;

export interface ReaderLayout {
  /** Two pages side by side. */
  spread: boolean;
  /** Width of one page column. */
  colW: number;
  /** Blank columns left of the page(s), centring them in the pane. */
  pad: number;
  /** Width of the page(s) and the gutter. */
  width: number;
  /** Text rows per page. */
  room: number;
  /** Pages the arrows turn at once. */
  step: number;
}

/** Geometry from the pane: `chatOuterW` wide (2-column margins each side), `chatH` rows tall. */
export function readerLayout(chatOuterW: number, chatH: number): ReaderLayout {
  const avail = Math.max(20, chatOuterW - 4);
  const half = Math.floor((avail - GUTTER) / 2);
  const spread = half >= MIN_SPREAD_COL;
  const colW = spread ? Math.min(MAX_COL, half) : Math.min(MAX_COL + 4, avail);
  const width = spread ? colW * 2 + GUTTER : colW;
  return { spread, colW, pad: Math.max(0, Math.floor((avail - width) / 2)), width, room: Math.max(3, chatH - CHROME_ROWS), step: spread ? 2 : 1 };
}

/** The page's lines wrapped to `inner` columns; a blank line stays a paragraph break. */
export function pageLines(text: string, inner: number): string[] {
  const out: string[] = [];
  for (const line of text.split("\n")) {
    if (!line.trim()) {
      if (out.length && out[out.length - 1] !== "") out.push("");
      continue;
    }
    for (const segs of wrapSegs([{ text: line }], inner)) out.push(segs.map((s) => s.text).join(""));
  }
  while (out.length && out[out.length - 1] === "") out.pop();
  return out;
}

/** The pages on screen: the left one, and the right one in a spread when the book has it. */
export function shownPages(o: Reader, layout: ReaderLayout): number[] {
  const total = (o.slug && libraryBook(o.slug)?.pages) || o.page;
  return layout.spread && o.page + 1 <= total ? [o.page, o.page + 1] : [o.page];
}

function linesOf(o: Reader, page: number, colW: number): string[] | undefined {
  const text = o.slug ? libraryPage(o.slug, page) : undefined;
  return text === undefined ? undefined : pageLines(text, colW);
}

export function readerMaxScroll(o: Reader, chatOuterW: number, chatH: number): number {
  if (!o.slug) return 0;
  const layout = readerLayout(chatOuterW, chatH);
  const longest = Math.max(0, ...shownPages(o, layout).map((p) => linesOf(o, p, layout.colW)?.length ?? 0));
  return Math.max(0, longest - layout.room);
}

function button(text: string, action: string, ctx: OverlayContext, on = true): Seg[] {
  const { t } = ctx;
  return on ? [{ text: ` ${text} `, fg: t.bg, bg: t.accent, bold: true, action }, { text: "  " }] : [{ text: ` ${text} `, fg: t.dim, bg: t.selected }, { text: "  " }];
}

/** A row of the reader: the pane's centring pad, then `segs`. */
function padded(layout: ReaderLayout, segs: Seg[], action?: string): Row {
  return { segs: [{ text: " ".repeat(layout.pad) }, ...segs], action };
}

/** `text` centred in `w` columns. */
function centred(text: string, w: number, fg: string): Seg[] {
  const left = Math.max(0, Math.floor((w - text.length) / 2));
  return [{ text: " ".repeat(left) }, { text, fg }, { text: " ".repeat(Math.max(0, w - left - text.length)) }];
}

function bookList(o: Reader, ctx: OverlayContext): Row[] {
  const { t, chatOuterW, chatH } = ctx;
  const boxW = Math.max(30, Math.min(100, chatOuterW - 4));
  const inner = boxW - 4;
  const books = libraryBooks();
  const body: Row[] = books.length
    ? listRows(
        books.map((b) => ({ label: b.title, detail: `${b.pages} p.` })),
        o.index,
        inner,
        t,
        Math.max(3, chatH - 8),
        "readerbook",
      )
    : [{ segs: [{ text: "No book indexed yet: run knowledge/setup.sh.", fg: t.dim }] }];
  body.push(blankRow(), { segs: [{ text: "↑↓ choose · ⏎ open · esc back to the chat", fg: t.dim }] });
  return [blankRow(), blankRow(), ...boxRows("library", body, chatOuterW - 4, t, boxW)];
}

export function readerRows(o: Reader, ctx: OverlayContext): Row[] {
  if (!o.slug) return bookList(o, ctx);
  const { t, chatOuterW, chatH } = ctx;
  const layout = readerLayout(chatOuterW, chatH);
  const { colW, room, width } = layout;
  const book = libraryBook(o.slug);
  const total = book?.pages ?? 0;
  const pages = shownPages(o, layout);
  const columns = pages.map((p) => linesOf(o, p, colW));
  const longest = Math.max(0, ...columns.map((c) => c?.length ?? 0));
  const scroll = Math.min(o.scroll, Math.max(0, longest - room));

  // Header: the book on the left, where the reader is on the right.
  const title: Seg[] = [{ text: book?.title ?? o.slug, fg: t.accent, bold: true }];
  if (book?.author) title.push({ text: ` · ${book.author}`, fg: t.dim });
  const where = `${pages.length > 1 ? `pages ${pages[0]}–${pages[1]}` : `page ${pages[0]}`} of ${total}`;
  const more = longest > room ? ` · lines ${scroll + 1}–${Math.min(longest, scroll + room)} of ${longest}` : "";
  const right: Seg[] = [{ text: where, fg: t.accent, bold: true }, { text: more, fg: t.dim }];
  const titleFit = fit(title, Math.max(10, width - segsWidth(right) - 2));
  const gap = Math.max(2, width - segsWidth(titleFit) - segsWidth(right));
  const rows: Row[] = [padded(layout, [...titleFit, { text: " ".repeat(gap) }, ...right]), padded(layout, [{ text: "─".repeat(width), fg: t.line }])];

  // The text: each column fitted to its width, the gutter between them.
  const cell = (col: string[] | undefined, i: number): Seg[] => {
    if (col === undefined) return i === 0 ? [{ text: book ? "This page is not in the index." : "This book is not in the index.", fg: t.red }] : [];
    if (!col.length) return i === 0 ? [{ text: "(page without text: a figure or a blank page)", fg: t.dim }] : [];
    return [{ text: col[scroll + i] ?? "", fg: t.text }];
  };
  for (let i = 0; i < room; i++) {
    const segs: Seg[] = [];
    columns.forEach((col, c) => {
      if (c > 0) segs.push({ text: "  │  ", fg: t.line });
      segs.push(...fit(cell(col, i), colW));
    });
    rows.push(padded(layout, segs));
  }

  // Page numbers under each column, as printed at the foot of a book page.
  const numbers: Seg[] = [];
  pages.forEach((p, c) => {
    if (c > 0) numbers.push({ text: " ".repeat(GUTTER) });
    numbers.push(...centred(`— ${p} —`, colW, t.dim));
  });
  rows.push(padded(layout, numbers), blankRow());

  const step = layout.step;
  rows.push(
    padded(layout, [
      ...button("◀ prev", `readerprev:${step}`, ctx, o.page > 1),
      ...button("next ▶", `readernext:${step}`, ctx, o.page + step <= total),
      ...button("mention in chat", `readermention:${pages.length}`, ctx),
      { text: `←→ ${step > 1 ? "pages" : "page"} · ↑↓ read on · b books · esc back to the chat`, fg: t.dim },
    ]),
  );
  return rows;
}
