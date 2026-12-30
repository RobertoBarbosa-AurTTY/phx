import { expect, test } from "vitest";
import { type Check, claims, compare, correction, type Finding, place, previous, type StageState, totals } from "./codetrust";

const finding = (title: string, stage: Finding["stage"] = "types", line = 1): Finding => ({ stage, severity: "high", certainty: "confirmed", blocks: true, title, file: "a.ts", line, evidence: "" });
const check = (number: number, findings: Finding[], types: StageState = "failed", cwd = "/a"): Check => ({
  number, id: `${cwd}${number}`, at: number, ms: 1, cwd, by: "you", request: "", said: "", files: [], findings, verdict: "rejected", reasons: [], mark: "", report: "CodeTrust: REJECTED",
  stages: [{ id: "types", state: types, seen: "", how: "", ms: 1 }, { id: "tests", state: "not_applicable", seen: "", how: "", ms: 0 }],
});

test("a finding is the same one when only its line moved", () => {
  const { resolved, still, fresh, unknown } = compare(check(2, [finding("b", "types", 9), finding("c")]), check(1, [finding("a"), finding("b")]));
  expect([resolved, still, fresh, unknown].map((l) => l.map((f) => f.title))).toEqual([["a"], ["b"], ["c"], []]);
});

test("what was not looked at again is not resolved", () => {
  const { resolved, unknown } = compare(check(2, [], "not_verified"), check(1, [finding("a")]));
  expect([resolved.length, unknown.length]).toEqual([0, 1]);
  // The stage ran, but without the tool that had found it.
  const by = (c: Check, how: string): Check => ({ ...c, stages: [{ ...c.stages[0]!, how }] });
  expect(compare(by(check(2, [], "warnings"), "gitleaks"), by(check(1, [finding("a")]), "gitleaks, semgrep"))).toMatchObject({ resolved: [], unknown: [{ title: "a" }] });
});

test("the check before is of the same folder", () => {
  const all = [check(2, []), check(1, [], "failed", "/b"), check(1, [])];
  expect(previous(all[0]!, all)?.id).toBe("/a1");
  expect(previous(all[1]!, all)).toBeUndefined();
});

test("a stage that did not run is counted as such, and one without use is not counted", () => {
  expect(totals([check(1, []), check(2, [], "not_verified")])).toMatchObject({ rejected: 2, approved: 0, ran: 1, stages: 2 });
});

test("what the conversation claims, and what it is asked to correct", () => {
  const blocks = [{ kind: "user", id: "1", text: "old" }, { kind: "user", id: "2", text: "add it" }, { kind: "text", id: "3", text: "Done." }] as const;
  expect(claims([...blocks])).toEqual({ request: "add it", said: "Done." });
  expect(claims([])).toEqual({ request: "", said: "" });
  expect(correction(check(1, []))).toContain("CodeTrust: REJECTED");
  expect([place(finding("a")), place({ ...finding("a"), file: null })]).toEqual(["a.ts:1", "–"]);
});
