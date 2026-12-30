import { expect, test } from "vitest";
import type { AttackFinding, Exchange } from "./attack";
import type { Finding, Report, Topic } from "./audit";
import type { Block } from "./engine";
import { addressIn, bestCut, filesIn, flawsOf, isOpen, layout, leads, type Place, reachKey, routeOf, shortestPlan, telling } from "./security-map";

const answer = (path: string, more: Partial<Exchange> = {}): Exchange => ({ method: "GET", path, reqHeaders: {}, status: 200, resHeaders: {}, resBody: "", ms: 1, ...more });
const attack = (probe: string, path: string, more: Partial<AttackFinding> = {}): AttackFinding => ({ probe, title: probe, severity: "high", verdict: "vulnerable", impact: "read", cwe: [], what: "", reading: "", proof: [answer(path)], ...more });
const finding = (more: Partial<Finding>): Finding => ({ scanner: "code", rule: "r", severity: "high", title: "t", where: "a.ts:1", evidence: "", refs: [], key: "k", ...more });
const topic = (id: string, findings: Finding[], priority: Topic["priority"] = "fix"): Topic => ({ id, priority, because: "", severity: "high", title: id, what: "", fix: "", confirm: "", findings });
const report = (...topics: Topic[]): Report => ({ dir: "", summary: "", topics });
const place = (path: string, file: string): Place => ({ path, file, line: 3, context: { from: 1, lines: [] } });
const none = new Set<string>();

test("only what got in is a flaw, and two probes of the same hole are one", () => {
  const flaws = flawsOf([attack("sqli-error", "/s?q='"), attack("sqli-blind", "/s?q=sleep"), attack("ssrf", "/x", { verdict: "blocked" })], undefined, []);
  expect(flaws.map((f) => [f.title, f.where, f.to])).toEqual([["SQL injection", "GET /s?q=", "data"]]);
});

test("the same flaw in the same file is one, seen twice; in another file it is another", () => {
  const same = finding({ file: "src\\app.ts", where: "src/app.ts:9", refs: ["CWE-79: XSS"] });
  const other = finding({ file: "src/b.ts", where: "src/b.ts:2", refs: ["CWE-79"] });
  const flaws = flawsOf([attack("reflected-xss", "/s?q=1")], report(topic("xss", [same, other])), [place("/s?q=1", "src/app.ts")]);
  expect(flaws.map((f) => [f.code.length, !!f.proof])).toEqual([[1, true], [1, false]]);
});

test("a dependency, a test and a missing header do not claim a way to the data; a key does, for who reads the code", () => {
  const flaws = flawsOf([attack("security-headers", "/")], report(topic("dep", [finding({ scanner: "deps", refs: ["CWE-89"] })]), topic("test", [finding({ refs: ["CWE-89"] })], "last"), topic("key", [finding({ scanner: "secrets" })])), []);
  expect(flaws.filter(leads).map((f) => [f.id, f.who])).toEqual([["code:key", "repo"]]);
});

test("the plan cuts where paths meet, and leaves nothing open", () => {
  const flaws = flawsOf([attack("reflected-xss", "/a"), attack("stored-xss", "/b"), attack("csrf", "/c"), attack("sqli-error", "/d"), attack("ssti", "/e"), attack("command-injection", "/f"), attack("open-redirect", "/g")], undefined, []);
  const plan = shortestPlan(flaws);
  // Three meet in the session; code on the server has no single change that closes it; the redirect does not reach the data.
  expect(plan).toEqual([reachKey("session"), "api:sqli-error:GET /d", "api:ssti:GET /e", "api:command-injection:GET /f"]);
  expect(flaws.filter((f) => isOpen(f, none))).toHaveLength(6);
  expect(flaws.filter((f) => isOpen(f, new Set(plan)))).toHaveLength(0);
  expect(bestCut(flaws, none)).toEqual({ id: reachKey("session"), closes: 3 });
  expect(bestCut(flaws, new Set(plan))).toBeUndefined();
  const equal = flawsOf([attack("reflected-xss", "/a"), attack("sqli-error", "/b", { severity: "critical" })], undefined, []);
  expect(bestCut(equal, none)?.id).toBe("api:sqli-error:GET /b");
});

test("reading another's record needs an account, unless nobody was logged in", () => {
  const flaws = flawsOf([attack("broken-access", "/o?id=1", { title: "bruno can read ana's object" }), attack("broken-access", "/p?id=1", { title: "a signed-out visitor can read ana's object" })], undefined, []);
  expect(flaws.map((f) => f.who)).toEqual(["customer", "anyone"]);
});

test("no card is over another", () => {
  const flaws = flawsOf([attack("reflected-xss", "/a"), attack("open-redirect", "/b"), attack("ssrf", "/c"), attack("xxe", "/d")], report(topic("key", [finding({ scanner: "secrets" })])), []);
  const at = layout(flaws);
  for (const column of [at.who, at.reach, at.flawY]) {
    const ys = [...column.values()].sort((a, b) => a - b);
    ys.slice(1).forEach((y, i) => expect(y - ys[i]!).toBeGreaterThanOrEqual(60));
    expect(Math.max(...ys)).toBeLessThan(at.height);
  }
  expect(layout([]).height).toBeGreaterThan(0);
});

test("the address and the files come from the conversation, the last ones first", () => {
  const edit = (id: string, file: string): Block => ({ kind: "tool", id, name: "Edit", input: { file_path: file }, status: "ok", diff: {} as never });
  const blocks: Block[] = [
    { kind: "text", id: "1", text: "running at http://localhost:3000/ and see https://example.com" },
    edit("2", "a.ts"),
    { kind: "tool", id: "3", name: "Bash", input: {}, status: "ok", result: "ready on http://0.0.0.0:8080" },
    edit("4", "job.py"),
    edit("5", "a.ts"),
  ];
  expect(addressIn(blocks)).toBe("http://127.0.0.1:8080");
  expect(addressIn(blocks.slice(0, 2))).toBe("http://localhost:3000");
  expect(addressIn([{ kind: "text", id: "1", text: "https://example.com" }])).toBeUndefined();
  expect(filesIn(blocks)).toEqual(["a.ts", "job.py"]);
});

test("a proof shows what matters in it", () => {
  expect(routeOf("/go?to=https%3A%2F%2Fx&a=1")).toBe("/go?to=&a=");
  expect(telling(answer("/go?to=x", { status: 302, resHeaders: { location: "https://x" } }))).toBe("→ https://x");
  expect(telling(answer("/s?q=%3Csvg%3E", { resBody: `${"a".repeat(50)}<svg>` }))).toBe(`…${"a".repeat(20)}<svg>`);
});
