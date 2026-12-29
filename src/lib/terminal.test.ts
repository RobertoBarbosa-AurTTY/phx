import { expect, test } from "bun:test";
import { splitKeys } from "./terminal.js";

test("cuts at each Enter, and keeps alt+Enter and arrows whole", () => {
  expect(splitKeys("one\rtwo\r").keys).toEqual(["one", "\r", "two", "\r"]);
  expect(splitKeys("a").keys).toEqual(["a"]);
  expect(splitKeys("a\x1b\rb\x1b[A\r").keys).toEqual(["a", "\x1b\r", "b\x1b[A", "\r"]);
});

test("a paste stays whole, also when it comes in several chunks", () => {
  expect(splitKeys("x\x1b[200~l1\rl2\x1b[201~\ry").keys).toEqual(["x", "\x1b[200~l1\rl2\x1b[201~", "\r", "y"]);
  const first = splitKeys("\x1b[200~l1\rl2");
  expect(first).toEqual({ keys: ["\x1b[200~l1\rl2"], paste: true });
  expect(splitKeys("\rl3\x1b[201~\r", first.paste)).toEqual({ keys: ["\rl3\x1b[201~", "\r"], paste: false });
});
