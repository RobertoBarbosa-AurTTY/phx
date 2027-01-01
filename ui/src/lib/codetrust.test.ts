import { expect, test } from "vitest";
import { type Check, claims, compare, correction, deliveries, type Finding, isolationOf, place, previous, type StageState, totals } from "./codetrust";

const finding = (title: string, stage: Finding["stage"] = "types", line = 1): Finding => ({ stage, severity: "high", blocks: true, title, file: "a.ts", line, evidence: "" });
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
  expect(compare(by(check(2, [], "warnings"), "npm test"), by(check(1, [finding("a")]), "npm test, cargo test"))).toMatchObject({ resolved: [], unknown: [{ title: "a" }] });
});

test("the check before is of the same folder", () => {
  const all = [check(2, []), check(1, [], "failed", "/b"), check(1, [])];
  expect(previous(all[0]!, all)?.id).toBe("/a1");
  expect(previous(all[1]!, all)).toBeUndefined();
});

test("a stage that did not run is counted as such, and one without use is not counted", () => {
  expect(totals([check(1, []), check(2, [], "not_verified")])).toMatchObject({ rejected: 2, approved: 0, ran: 1, stages: 2 });
});

test("a work counts once, by how it ended, for the model that did it", () => {
  const round = (id: string, n: number, model: string, verdict: Check["verdict"]): Check => ({ ...check(n, []), verdict, delivery: { id, round: n, model, reviewer: null, items: [] } });
  // The newest first, as they are read.
  const all = [round("c", 1, "Grok", "approved"), round("b", 4, "Sonnet", "rejected"), round("a", 2, "Sonnet", "incomplete"), round("a", 1, "Sonnet", "rejected"), check(1, [])];
  expect(deliveries(all)).toEqual([
    { model: "Sonnet", works: 2, first: 0, unfinished: 1, rounds: 3 },
    { model: "Grok", works: 1, first: 1, unfinished: 0, rounds: 1 },
  ]);
});

test("what the conversation claims, and what it is asked to correct", () => {
  const blocks = [{ kind: "user", id: "1", text: "old" }, { kind: "user", id: "2", text: "add it" }, { kind: "text", id: "3", text: "Done." }] as const;
  expect(claims([...blocks])).toEqual({ request: "add it", said: "Done." });
  expect(claims([])).toEqual({ request: "", said: "" });
  expect(correction(check(1, []))).toContain("CodeTrust: REJECTED");
  expect([place(finding("a")), place({ ...finding("a"), file: null })]).toEqual(["a.ts:1", "–"]);
});

test("a check is as isolated as its least isolated stage", () => {
  const of = (...all: ("on" | "net" | "off" | undefined)[]) => isolationOf({ stages: all.map((isolation) => ({ id: "tests", state: "verified", seen: "", how: "", ms: 0, isolation })) } as unknown as Check);
  expect(of(undefined, "on", "on")).toBe("on");
  expect(of(undefined, "on", "off")).toBe("off");
  expect(of(undefined, undefined)).toBeUndefined();
});
