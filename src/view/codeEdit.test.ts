import { describe, expect, test } from "bun:test";
import { themes } from "../theme.js";
import { placeCursor } from "../ui/app/keys.js";
import { codeBlockAt, codeEditorRows, langOf, replaceCodeBlock } from "./codeEdit.js";

const t = themes[0]!;
const REPLY = "Look:\n```ts\nlet a = 1;\n```\n```chart\nx: 1\n```\n~~~sh\nls\n```\n~~~\nend";

describe("code blocks of a reply", () => {
  test("are counted without the charts", () => {
    expect([0, 1, 2].map((n) => codeBlockAt(REPLY, n))).toEqual([{ code: "let a = 1;", lang: "ts" }, { code: "ls\n```", lang: "sh" }, undefined]);
  });
  test("one is replaced and nothing else changes", () => {
    expect(replaceCodeBlock(REPLY, 0, "a\nb")).toBe(REPLY.replace("let a = 1;", "a\nb"));
    expect(codeBlockAt(replaceCodeBlock(REPLY, 1, "pwd"), 1)?.code).toBe("pwd");
    expect(replaceCodeBlock(REPLY, 9, "x")).toBe(REPLY);
  });
  test("one still being written, without its end, works too", () => {
    expect(codeBlockAt("```js\na\nb", 0)).toEqual({ code: "a\nb", lang: "js" });
    expect(replaceCodeBlock("```js\na", 0, "z")).toBe("```js\nz");
  });
});

test("the language comes from the extension", () => {
  expect(["a.tsx", "a.py", "Makefile", "x.d.mts"].map(langOf)).toEqual(["ts", "py", "", "ts"]);
});

describe("the editor", () => {
  const editor = (value: string, cursor: number, cols = 80) => codeEditorRows({ editor: { value, cursor }, lang: "", label: "x", original: "a" }, cols, t, "save");
  const text = (r: { segs: { text: string }[] }) => r.segs.map((s) => s.text).join("");
  /** The character under the cursor, and the position a click on it asks for. */
  const cursor = (value: string, at: number, cols?: number) => {
    const seg = editor(value, at, cols).flatMap((r) => r.segs).find((s) => s.bg === t.accent && s.action?.startsWith("ce:pos"))!;
    return [seg.text, seg.action!];
  };

  test("draws the cursor on its character", () => {
    expect(cursor("ab\ncd", 4)).toEqual(["d", "ce:pos:1:1"]);
    expect(cursor("ab\ncd", 2)).toEqual([" ", "ce:pos:0:2"]); // the end of the line
  });

  test("with tabs too, and a click there goes back to the same place", () => {
    const value = "x\n\t\tif y";
    const at = value.indexOf("y");
    const [char, action] = cursor(value, at);
    expect(char).toBe("y");
    const [line, col] = action!.split(":").slice(2).map(Number);
    expect(placeCursor({ editor: { value, cursor: 0 } }, line!, col!).editor.cursor).toBe(at);
  });

  test("a click past the end or outside the text stays inside it", () => {
    const place = (l: number, c: number | "end") => placeCursor({ editor: { value: "ab\ncd", cursor: 0 } }, l, c).editor.cursor;
    expect([place(0, 99), place(9, "end"), place(-1, 0), place(1, 1)]).toEqual([2, 5, 0, 4]);
  });

  test("a long line scrolls to keep the cursor in sight, and no row is wider than the screen", () => {
    const value = `${"a".repeat(200)}Z`;
    expect(cursor(value, 200, 40)[0]).toBe("Z");
    for (const r of editor(value, 200, 40).slice(1, 2)) expect(text(r).length).toBe(40);
  });

  test("says when something changed", () => {
    expect(text(editor("a", 0)[0]!)).not.toContain("modified");
    expect(text(editor("b", 0)[0]!)).toContain("modified");
  });
});
