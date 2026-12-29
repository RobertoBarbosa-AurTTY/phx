import { describe, expect, test } from "bun:test";
import { type Book, findBook } from "./library";

const book = (slug: string, title: string): Book => ({ slug, title, author: "", pages: 1, version: "v", pdf: true });
const llm = book("Hands-On-Large-Language-Models", "Hands-On Large Language Models");
const books = [book("designing-data-intensive-applications", "Designing Data-Intensive Applications"), llm];

describe("findBook", () => {
  test("a slug with capitals is found, whole, in part or by initials", () => {
    expect(findBook(books, llm.slug)).toBe(llm);
    expect(findBook(books, "large-language")).toBe(llm);
    expect(findBook(books, "hollm")).toBe(llm);
  });
  test("an unknown or empty name finds nothing", () => {
    expect(findBook(books, "nao-existe")).toBeUndefined();
    expect(findBook(books, "  ")).toBeUndefined();
  });
});
