/** The small modules everything else shares: paths, format, jsonl, frontmatter; and that the web writes numbers the same way. */
import { afterEach, describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import * as web from "../../web/src/lib/format";
import { clock, compact, dayMonth, elapsed, localDay, money, usd } from "./format.js";
import { readFrontmatter } from "./frontmatter.js";
import { appendJsonl, readJsonl } from "./jsonl.js";
import { cachePath, configPath, dataPath, deepseekPath, statePath } from "./paths.js";

describe("paths", () => {
  const names = ["XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"];
  const saved = names.map((n) => process.env[n]);
  afterEach(() => names.forEach((n, i) => (saved[i] === undefined ? delete process.env[n] : (process.env[n] = saved[i]))));

  test("default to the usual folders", () => {
    for (const n of names) delete process.env[n];
    expect([configPath("a"), statePath(), dataPath(), cachePath("k", "i")]).toEqual([".config/phoenix-a/a", ".local/state/phoenix-a", ".local/share/phoenix-a", ".cache/phoenix-a/k/i"].map((p) => join(homedir(), p)));
  });
  test("follow XDG, except the deepseek MCP's own", () => {
    for (const n of names) process.env[n] = `/x/${n}`;
    expect([configPath(), statePath("a"), dataPath(), cachePath()]).toEqual(["/x/XDG_CONFIG_HOME/phoenix-a", "/x/XDG_STATE_HOME/phoenix-a/a", "/x/XDG_DATA_HOME/phoenix-a", "/x/XDG_CACHE_HOME/phoenix-a"]);
    expect(deepseekPath("u")).toBe(join(homedir(), ".cache/deepseek/u"));
  });
});

describe("format", () => {
  test("numbers stay short, and never show 1000k or 10.0k", () => {
    const cases: [number, string][] = [[0, "0"], [999, "999"], [1000, "1.0k"], [9449, "9.4k"], [9960, "10k"], [31_400, "31k"], [999_600, "1.0M"], [2_340_000, "2.3M"]];
    for (const [n, text] of cases) expect([n, compact(n), web.compact(n)]).toEqual([n, text, text]);
  });
  test("money shows cents only when they matter", () => {
    expect([0, 0.0042, 0.123, 3.5].map(money)).toEqual(["$0", "$0.0042", "$0.12", "$3.50"]);
    expect([0, 0.0042, 0.123, 3.5].map(usd)).toEqual(["$0", "$0.0042", "$0.123", "$3.50"]);
    for (const v of [0, 0.0042, 0.123, 3.5]) expect([web.money(v), web.usd(v)]).toEqual([money(v), usd(v)]);
    expect(web.money(-0.5)).toBe("-$0.50");
  });
  test("time running is the same in the web", () => {
    for (const [ms, text] of [[-5, "0s"], [12_000, "12s"], [59_999, "59s"], [125_000, "2m05"]] as const) expect([elapsed(ms), web.elapsed(ms)]).toEqual([text, text]);
  });
  test("dates are local", () => {
    const d = new Date(2026, 0, 5, 7, 3);
    expect([localDay(d), dayMonth(d), clock(d)]).toEqual(["2026-01-05", "05/01", "07:03"]);
  });
});

test("jsonl: a broken line is skipped, a missing file is empty", () => {
  const dir = mkdtempSync(join(tmpdir(), "phx-jsonl-"));
  const file = join(dir, "new/folder/a.jsonl");
  expect(readJsonl(file)).toEqual([]);
  appendJsonl(file, { a: 1 });
  appendJsonl(file, { a: 2 });
  expect(readJsonl<{ a: number }>(file)).toEqual([{ a: 1 }, { a: 2 }]);
  writeFileSync(file, '{"a":1}\n\n{"a":');
  expect(readJsonl<{ a: number }>(file)).toEqual([{ a: 1 }]);
  rmSync(dir, { recursive: true });
});

test("frontmatter: header and body, or undefined", () => {
  expect(readFrontmatter('---\r\nId: 7\r\nname: "A b"\r\n# note: x\r\nurl: http://a:1\r\n---\r\nbody\n---\nmore')).toEqual({ meta: { id: "7", name: "A b", url: "http://a:1" }, body: "body\n---\nmore" });
  expect(readFrontmatter("no header")).toBeUndefined();
});
