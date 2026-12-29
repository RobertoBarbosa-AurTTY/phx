import { describe, expect, it } from "bun:test";
import { CODE, DEPS, SECRETS, type Finding, dedupe, fixedVersion, maskSecret } from "./security.js";
import { buildReport, compareVersions, inTest, whenAffected } from "./securityReport.js";

const range = (introduced: string, fixed: string) => ({ package: { name: "vite" }, ranges: [{ type: "SEMVER", events: [{ introduced }, { fixed }] }] });
const VITE = { id: "GHSA-1", summary: "Remote code execution", details: "### Summary\n\nBad.\n\n### Impact\n\nOnly apps that use `--host`.\n\n### Details\n\nLong ![x](https://evil.example/p.png)", affected: [range("8.3.0", "8.3.7"), range("7.0.0", "7.3.8")] };
const osv = (vulnerability: object, version: string, groups: string[] = [], score = "9.1") =>
  DEPS.parse(JSON.stringify({ results: [{ source: { path: "/p/bun.lock" }, packages: [{ package: { name: "vite", version, ecosystem: "npm" }, dependency_groups: groups, vulnerabilities: [vulnerability], groups: [{ ids: ["GHSA-1"], aliases: [], max_severity: score }] }] }] }));
const code = (over: Partial<Finding> = {}): Finding => ({ scanner: "code", rule: "raw-query", severity: "high", title: "t", where: "a.py:1", file: "a.py", line: 1, evidence: "", refs: ["CWE-89: SQL"], key: "a.py:1:raw-query", confidence: "low", ...over });
const topic = (...findings: Finding[]) => buildReport("/p", findings).topics[0]!;

describe("dependencies", () => {
  it("picks the fix of the line of versions in use", () => {
    expect(fixedVersion(VITE, "vite", "8.3.5")).toBe("8.3.7");
    expect(fixedVersion(VITE, "vite", "7.1.0")).toBe("7.3.8");
    expect(fixedVersion(VITE, "vite", "9.0.0")).toBeUndefined();
    expect(compareVersions("1.10.0", "1.9.9")).toBeGreaterThan(0);
  });
  it("says what to update to and when the flaw applies, without the advisory's pictures", () => {
    const [f] = osv(VITE, "8.3.5");
    expect(f!.affected).toBe("Only apps that use `--host`.");
    expect(f!.message).not.toContain("evil.example");
    expect(topic(f!)).toMatchObject({ priority: "fix", title: "Update vite from 8.3.5 to 8.3.7" });
  });
  it("several flaws of a package are one update, to the version that closes all", () => {
    const [a] = osv(VITE, "8.3.5");
    const b = { ...a!, rule: "GHSA-2", key: "b", pkg: { ...a!.pkg!, fixed: "8.3.10" } };
    const { topics } = buildReport("/p", [a!, b]);
    expect(topics).toHaveLength(1);
    expect(topics[0]!.title).toEndWith("to 8.3.10");
    expect(topics[0]!.fix).toContain("one update closes all 2");
  });
  it("does not promise that an update closes a flaw without a fix", () => {
    const [a] = osv(VITE, "8.3.5");
    const b = { ...a!, rule: "GHSA-2", key: "b", pkg: { ...a!.pkg!, fixed: undefined } };
    expect(topic(a!, b).fix).not.toContain("closes all");
    expect(topic(a!, b).fix).toContain("GHSA-2");
  });
  it("a development tool waits, unless the flaw is used in real attacks", () => {
    expect(topic(...osv(VITE, "8.3.5", ["dev"])).priority).toBe("check");
    const known = { ...VITE, references: [{ url: "https://www.cisa.gov/known-exploited-vulnerabilities-catalog?x" }] };
    expect(topic(...osv(known, "8.3.5", ["dev"])).priority).toBe("fix");
  });
});

describe("code and secrets", () => {
  it("explains a known weakness; an unknown one keeps the tool's own words", () => {
    expect(topic(code()).what).toContain("SQL injection");
    expect(topic(code({ refs: ["CWE-9999: x"], message: "The rule's words." })).what).toBe("The rule's words.");
  });
  it("does not explain a broad CWE with the text of one rule", () => {
    expect(topic(code({ rule: "weak-hash", refs: ["CWE-310: x"], message: "MD5 is weak." })).what).toBe("MD5 is weak.");
  });
  it("a secret outside the tests comes first; only in tests, last", () => {
    const secret = (file: string) => SECRETS.parse(JSON.stringify([{ RuleID: "k", File: file, StartLine: 1 }]))[0]!;
    const { topics } = buildReport("/p", [secret("src/a.test.ts"), code(), secret("src/a.ts")]);
    expect(topics.map((t) => t.priority)).toEqual(["fix", "check", "last"]);
    expect(inTest(code({ file: "src/latest/contest.ts" }))).toBe(false);
  });
  it("the same rule twice on a line is one finding", () => {
    const hit = { check_id: "a.b", path: "/p/x.ts", start: { line: 22 }, extra: {} };
    expect(dedupe(CODE.parse(JSON.stringify({ results: [hit, { ...hit, start: { line: 22, col: 60 } }] })))).toHaveLength(1);
  });
  it("loses no finding, and nothing found is not 'safe'", () => {
    const all = [code(), code({ where: "b.py:2" }), ...osv(VITE, "8.3.5")];
    expect(buildReport("/p", all).topics.flatMap((t) => t.findings)).toHaveLength(3);
    expect(buildReport("/p", []).summary).toContain("does not mean that the system is safe");
  });
});

it("an advisory without sections gives its first paragraph", () => {
  expect(whenAffected("Plain text.")).toBe("Plain text.");
  expect(whenAffected("")).toBe("");
});

it("masks every line of a key cut by the excerpt", () => {
  const row = "Ab1".repeat(20);
  expect(maskSecret(`${row}\n${row}\n${row}`)).not.toContain(row);
  expect(maskSecret(`-----BEGIN RSA PRIVATE KEY-----\n${"x".repeat(20)}`)).not.toContain("xxxx");
});
