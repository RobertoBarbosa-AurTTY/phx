import { expect, test } from "vitest";
import { callCounts, callsOf, type CodeFile, type Edge, type Index, latestPackage, lineOf, mostUsed, place, placeImpact, scopeOf, shortPath, symbolKey, symbolUse, treeOf } from "./codegraph";

const file = (path: string, more: Partial<CodeFile> = {}): CodeFile => ({ path, package: "ui", role: path.endsWith(".tsx") ? "component" : "module", lines: 1, symbols: [], problem: null, changed: 0, ...more });
const edge = (from: number, to: number, names = ["x"], type_only = false): Edge => ({ from, to, line: 1, type_only, names });
const make = (files: CodeFile[], edges: Edge[] = []): Index => ({ files, edges, calls: [], cycles: [], unresolved: [], parsed: 0, at: 0 });
const ui = make(
  [file("ui/src/main.tsx"), file("ui/src/chat/a.tsx"), file("ui/src/shop/b.tsx"), file("ui/src/lib/x.ts"), file("ui/src/lib/y.ts"), file("ui/vite.config.ts"), file("cli/z.ts", { package: "cli", changed: 9 })],
  [edge(0, 1), edge(0, 2), edge(0, 3), edge(1, 3, ["a", "*"]), edge(2, 3, ["*"]), edge(2, 4), edge(6, 3, ["b"])],
);

test("a scope has one package, and still knows who uses it from outside", () => {
  const scope = scopeOf(ui, "ui");
  expect(scope.files).toEqual([0, 1, 2, 3, 4, 5]);
  expect(scope.edges).toHaveLength(6);
  expect(scope.usedBy.get(3)).toHaveLength(4);
  expect(scopeOf(ui, undefined).files).toHaveLength(7);
  expect(latestPackage(ui)).toBe("cli");
  expect(mostUsed(ui, scope)).toBe(3);
  expect(mostUsed(make([]), scopeOf(make([]), undefined))).toBeUndefined();
});

test("what most folders use is on the right, and nothing is on top of anything", () => {
  const scope = scopeOf(ui, "ui");
  const placed = place(ui, scope.files, scope.edges, (i) => scope.usedBy.get(i)?.length ?? 0);
  expect(placed.boxes.map((b) => b.name)).toEqual(["ui", "src", "chat", "shop", "lib"]);
  expect(placed.at.get(3)!.y).toBeLessThan(placed.at.get(4)!.y);
  expect(new Set([...placed.at.values()].map((p) => `${p.x},${p.y}`)).size).toBe(6);
  expect(lineOf(placed, 0, 3)).toMatch(/^M/);
  expect(lineOf(placed, 0, 6)).toBeUndefined();
});

test("a folder too big goes on in another box", () => {
  const big = make(Array.from({ length: 95 }, (_, i) => file(`ui/src/lib/f${i}.ts`)));
  const placed = place(big, big.files.map((_, i) => i), [], () => 0);
  expect(placed.boxes.map((b) => [b.name, b.count])).toEqual([["lib (1/3)", 40], ["lib (2/3)", 40], ["lib (3/3)", 15]]);
  expect(placed.at.size).toBe(95);
});

test("each step of the impact has its column", () => {
  const { steps, at } = placeImpact(ui, 3, [
    { file: 1, steps: 1, via: 3, line: 1 },
    { file: 0, steps: 2, via: 1, line: 1 },
  ]);
  expect(steps).toEqual([[3], [1], [0]]);
  expect(at.get(3)!.x).toBeLessThan(at.get(1)!.x);
  expect(placeImpact(ui, 5, []).steps).toEqual([[5]]);
});

test("who takes a whole file is not counted as using a symbol", () => {
  const scope = scopeOf(ui, undefined);
  expect(symbolUse(scope, 3, "a")).toEqual({ named: 1, whole: 1 });
  expect(symbolUse(scope, 3, "b")).toEqual({ named: 1, whole: 2 });
});

test("the calls of a file are those with other files, and a symbol counts all of its own", () => {
  const call = (from: number, by: string, to: number, name: string) => ({ from, by, to, name, line: 1 });
  const index = { ...ui, calls: [call(1, "A", 3, "x"), call(3, "y", 3, "x"), call(3, "x", 4, "z")] };
  expect(callsOf(index, 3).by.map((c) => c.by)).toEqual(["A"]);
  expect(callsOf(index, 3).to.map((c) => c.name)).toEqual(["z"]);
  expect(callCounts(index).get(symbolKey(3, "x"))).toBe(2);
  expect(callCounts(index).get(symbolKey(4, "x"))).toBeUndefined();
});

test("the tree and the short names", () => {
  const tree = treeOf(ui, [0, 1, 2, 3, 4, 5]);
  expect([tree.files, tree.branches[0]!.name, tree.branches[0]!.count]).toEqual([[5], "src", 5]);
  expect(tree.branches[0]!.branches.map((b) => b.path)).toEqual(["src/chat", "src/shop", "src/lib"]);
  expect(treeOf(ui, [3, 6], true).branches.map((b) => b.name)).toEqual(["ui", "cli"]);
  expect([shortPath(ui.files[3]!), shortPath(ui.files[5]!)]).toEqual(["lib/x.ts", "vite.config.ts"]);
});
