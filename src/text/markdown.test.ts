import { describe, expect, test } from "bun:test";
import { themes } from "../theme.js";
import { codeBlockAt } from "../view/codeEdit.js";
import { copyStore, inline, markdownRows } from "./markdown.js";
import { segsWidth } from "./segments.js";

const t = themes[0]!;
const lines = (md: string, cols = 60) => markdownRows(md, cols, t).map((r) => r.segs.map((s) => s.text).join("").trimEnd());
const find = (md: string, text: string) => inline(md, t).find((s) => s.text === text);

describe("blocks", () => {
  test("lists, checkboxes and quotes", () => {
    expect(lines("- a\n  - b\n1. c\n- [ ] d\n- [x] e\n> q")).toEqual(["• a", "  • b", "1. c", "☐ d", "☑ e", "│ q"]);
  });
  test("blank lines never pile up, nor stay at the ends", () => {
    expect(lines("\n\na\n\n\n\nb\n\n")).toEqual(["a", "", "b"]);
    expect(lines("")).toEqual([]);
  });
  test("headings keep their text, and a rule fits the screen", () => {
    expect(lines("# One\n## Two\n### Three").filter(Boolean)).toEqual(["One", "━━━━━", "▍ Two", "Three"]);
    expect(lines("---", 10)).toEqual(["─".repeat(10)]);
  });
  test("Markdown inside a code block stays as written, even without its end", () => {
    const out = lines("```\n# not a title\n- **x**").join("\n");
    expect(out).toContain("# not a title");
    expect(out).toContain("- **x**");
  });
  test("a callout has its label, and an unknown one is a plain quote", () => {
    expect(lines("> [!WARNING]\n> careful").join("\n")).toMatch(/warning[\s\S]*careful/i);
    expect(lines("> [!FOO] x")).toEqual(["│ [!FOO] x"]);
  });
  test("a missing image says so", () => {
    expect(lines("![chart](/nope/x.png)")[0]).toContain("not found: /nope/x.png");
  });
  test("nothing is wider than the screen", () => {
    const md = `# ${"title ".repeat(20)}\n${"word ".repeat(40)}\n- ${"x".repeat(90)}\n> ${"q ".repeat(50)}\n| a | b |\n|---|---|\n| ${"c ".repeat(40)} | d |\n\`\`\`ts\n${"y".repeat(100)}\n\`\`\``;
    for (const cols of [30, 80]) for (const r of markdownRows(md, cols, t)) expect(segsWidth(r.segs)).toBeLessThanOrEqual(cols);
  });
  test("escape codes in an answer do not reach the terminal", () => {
    expect(lines("a\x1b[31mb\x1b]0;title\x07c")).toEqual(["abc"]);
  });
});

test("the copy button and the editor talk about the same block", () => {
  const md = "```ts\none\n```\n```progress\nx: 1/2\n```\n- item\n~~~\ntwo\n~~~\n";
  const actions = markdownRows(md, 60, t, { id: "m1" }).flatMap((r) => r.segs.map((s) => s.action)).filter((a) => a?.startsWith("copy:"));
  expect(actions).toEqual(["copy:m1:0", "copy:m1:1"]);
  for (const n of [0, 1]) expect(copyStore.get(`copy:m1:${n}`)).toBe(codeBlockAt(md, n)!.code);
});

describe("inside a line", () => {
  test("styles apply to their words only", () => {
    expect(find("a **b** c", "b")).toMatchObject({ bold: true });
    expect(find("a *b* c", "b")).toMatchObject({ italic: true });
    expect(find("a ~~b~~ c", "b")).toMatchObject({ strike: true });
    expect(find("a `**b**` c", "**b**")?.bold).toBeUndefined();
    expect(inline("a **b** c", t).map((s) => s.text)).toEqual(["a ", "b", " c"]);
  });
  test("multiplication and snake_case are not styles", () => {
    for (const s of ["2 * 3 * 4", "a*b*c", "my_var_name"]) expect(inline(s, t)).toHaveLength(1);
  });
  test("an image opens with a click", () => {
    expect(inline("see ![shot](a/b.png)", t).at(-1)).toMatchObject({ action: "img:a/b.png", text: expect.stringContaining("shot") });
    expect(find("in `a/b.png`", "a/b.png")?.action).toBe("img:a/b.png");
  });
});
