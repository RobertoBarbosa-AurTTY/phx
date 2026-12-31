import { expect, test } from "vitest";
import { idsOf } from "./graph-view";

test("a new node does not change what the others are called", () => {
  const node = (title: string, book = 0, depth = 1) => ({ title, book, depth });
  const link = { tree: [], same: [] };
  const before = idsOf({ nodes: [node("A", 0, 0), node("Summary"), node("Summary")], ...link });
  const after = idsOf({ nodes: [node("A", 0, 0), node("Summary"), node("Summary"), node("phx", 3, 0), node("Summary", 3)], ...link });
  expect(after.slice(0, 3)).toEqual(before);
  expect(new Set(after).size).toBe(5);
});
