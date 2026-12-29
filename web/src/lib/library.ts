/** The books of phx's Knowledge Engine, as the reader (components/library) shows them. */
import { fold } from "./format";
export interface Book {
  slug: string;
  title: string;
  author: string;
  pages: number;
  /** Changes when the file changes, so an old image is never shown. */
  version: string;
  /** Its PDF is on this computer: the real pages can be shown, not only their text. */
  pdf: boolean;
}
export interface Heading {
  depth: number;
  title: string;
  page: number;
}
export interface Passage {
  slug: string;
  page: number;
  /** The words found are between MARK[0] and MARK[1]. */
  text: string;
}
export const MARK = ["\u0001", "\u0002"] as const;
/** words = the letters typed; meaning = what the question is about, in any language. */
export type SearchMode = "words" | "meaning";

/** Widths a page is drawn in: the shelf and the reader. */
export const WIDTHS = { cover: 360, page: 1600 } as const;
export const imageUrl = (b: Book, page: number, size: keyof typeof WIDTHS) => `/api/library/${encodeURIComponent(b.slug)}/${page}?size=${size}&v=${b.version}`;
/** What phx turns into a link to the page (phoenix-a/src/lib/knowledge.ts). */
export const citation = (slug: string, page: number) => `library:${slug}#p${page}`;

/** Where the library opens: a view of the learning page, on the shelf or on a page of a book. */
export const LIBRARY = "/learning?library";
export const bookHref = (book: string, page?: string | number) => `/learning?${new URLSearchParams({ book, ...(page !== undefined && page !== "" && { p: String(page) }) })}`;

/** A book by its slug, part of its title, or initials ("ddia"), as in `/library ddia 42`. */
export function findBook(books: Book[], name: string): Book | undefined {
  const q = fold(name.trim());
  if (!q) return;
  // Slugs come from file names, which may have capitals: they are folded like what was asked.
  return books.find((b) => fold(b.slug) === q) ?? books.find((b) => fold(b.slug).includes(q) || fold(b.title).includes(q)) ?? books.find((b) => fold(b.slug).split("-").map((w) => w[0]).join("").startsWith(q));
}
