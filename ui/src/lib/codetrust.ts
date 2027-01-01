/** The checks of what changed (`crates/trust`), and what the page derives from them. The verdict is never made here. */
import type { Block } from "./engine";

/** Those of a check asked for by hand; the end of a work has two more. */
export const STAGES = ["changes", "types", "tests"] as const;
export type StageId = (typeof STAGES)[number] | "plan" | "review";
export type StageState = "not_applicable" | "verified" | "warnings" | "not_verified" | "failed";
export type Verdict = "approved" | "approved_with_warnings" | "incomplete" | "rejected";

/** Where the commands of the project ran: apart from the files of the user and the network, or not. */
export type Isolation = "on" | "net" | "off";
export const ISOLATION: Record<Isolation, string> = { on: "isolated, without network", net: "isolated, with network", off: "not isolated" };

export interface Stage {
  id: StageId;
  state: StageState;
  seen: string;
  how: string;
  ms: number;
  /** Only when a command of the project ran, and since phx isolates them. */
  isolation?: Isolation;
}
export interface Finding {
  stage: StageId;
  severity: "high" | "medium" | "low";
  blocks: boolean;
  title: string;
  file: string | null;
  line: number | null;
  evidence: string;
}
/** Something that was asked for, and what became of it. */
export interface Item {
  text: string;
  state: "delivered" | "partial" | "missing" | "not_verified";
  proof: string;
}
/** What the check of a finished work tells besides. */
export interface Delivery {
  /** The same in every round of one work. */
  id: string;
  /** From 1. */
  round: number;
  /** Who did the work, and who reviewed it. */
  model: string;
  reviewer: string | null;
  items: Item[];
}
export interface Change {
  path: string;
  what: "new" | "changed" | "renamed" | "deleted";
  added: number;
  removed: number;
}
export interface Check {
  /** In its folder, from 1. */
  number: number;
  id: string;
  at: number;
  ms: number;
  cwd: string;
  by: "you" | "agent" | "phx";
  delivery?: Delivery;
  request: string;
  said: string;
  files: Change[];
  stages: Stage[];
  findings: Finding[];
  verdict: Verdict;
  reasons: string[];
  /** Of the files as they were checked. */
  mark: string;
  /** For whoever corrects the code. */
  report: string;
}
export interface Now {
  files: Change[];
  plan: { commands: { stage: StageId; dir: string; line: string }[]; missing: [StageId, string][] };
  mark: string;
  isolation: Isolation;
  /** Why the commands could not run so. */
  problem: string | null;
}

/** The check before this one in the same folder. */
export const previous = (check: Check, all: Check[]) => all.find((c) => c.cwd === check.cwd && c.number === check.number - 1);

/** Whether all that looked at this stage before looked at it again. */
function again(check: Check, before: Check, id: StageId) {
  const [now, then] = [check, before].map((c) => c.stages.find((s) => s.id === id));
  if (!now || now.state === "not_verified" || now.state === "not_applicable") return false;
  const tools = now.how.split(", ");
  return !then || then.how.split(", ").every((tool) => tools.includes(tool));
}
/** The line moves when the file is edited, so it does not tell one finding from another. */
const key = (f: Finding) => [f.stage, f.file, f.title].join("\n");

/** What became of the findings of the check before. One that nothing looked for again is unknown, never resolved. */
export function compare(check: Check, before: Check) {
  const [now, then] = [check, before].map((c) => new Set(c.findings.map(key))) as [Set<string>, Set<string>];
  const gone = before.findings.filter((f) => !now.has(key(f)));
  return {
    resolved: gone.filter((f) => again(check, before, f.stage)),
    unknown: gone.filter((f) => !again(check, before, f.stage)),
    still: check.findings.filter((f) => then.has(key(f))),
    fresh: check.findings.filter((f) => !then.has(key(f))),
  };
}

export function totals(checks: Check[]) {
  const of = (v: Verdict) => checks.filter((c) => c.verdict === v).length;
  const stages = checks.flatMap((c) => c.stages).filter((s) => s.state !== "not_applicable");
  return { approved: of("approved"), warnings: of("approved_with_warnings"), incomplete: of("incomplete"), rejected: of("rejected"), ran: stages.filter((s) => s.state !== "not_verified").length, stages: stages.length };
}

/** How each model delivers: its works, those that were whole at the first time, and the rounds they took. */
export function deliveries(checks: Check[]) {
  const works = new Map<string, Check>();
  // The newest first: the first one of each work is how it ended.
  for (const c of checks) if (c.delivery && !works.has(c.delivery.id)) works.set(c.delivery.id, c);
  const models = new Map<string, Check[]>();
  for (const c of works.values()) models.set(c.delivery!.model, [...(models.get(c.delivery!.model) ?? []), c]);
  return [...models]
    .map(([model, ended]) => {
      const passed = ended.filter((c) => c.verdict !== "rejected");
      return { model, works: ended.length, first: passed.filter((c) => c.delivery!.round === 1).length, unfinished: ended.length - passed.length, rounds: ended.reduce((sum, c) => sum + c.delivery!.round, 0) / ended.length };
    })
    .sort((a, b) => b.works - a.works);
}

/** How the commands of a check ran, the least isolated first; nothing when none did, or when it is not known. */
export const isolationOf = (check: Check) => (["off", "net", "on"] as const).find((i) => check.stages.some((s) => s.isolation === i));

/** The last thing asked for in the conversation, and the last thing it answered. */
export function claims(blocks: Block[]) {
  const last = (kind: "user" | "text") => {
    const block = blocks.findLast((b) => b.kind === kind);
    return block && "text" in block ? block.text : "";
  };
  return { request: last("user"), said: last("text") };
}

/** What is written in the chat box to have it corrected. The user sends it. */
export const correction = (check: Check) => `Correct what this check of your changes confirmed, without weakening any test or setting. Then check it again.\n\n${check.report}`;

export const place = (f: Finding) => (f.file ? `${f.file}${f.line ? `:${f.line}` : ""}` : "–");
