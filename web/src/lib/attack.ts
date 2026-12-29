// The shapes the attacker streams (src/lib/attack.ts, scripts/attack.ts of the engine). The tab only
// renders this JSON; the probes and the scope lock live in the engine, which the web cannot import.
import type { Severity } from "./audit";

export type { Severity };
export type Impact = "read" | "write" | "rce";
export type Verdict = "vulnerable" | "blocked" | "inconclusive" | "held";
export type Mode = "local" | "prod";

export interface Exchange {
  method: string;
  path: string;
  reqHeaders: Record<string, string>;
  reqBody?: string;
  status: number;
  resHeaders: Record<string, string>;
  resBody: string;
  ms: number;
  error?: string;
}

export interface AttackFinding {
  probe: string;
  title: string;
  severity: Severity;
  verdict: Verdict;
  impact: Impact;
  cwe: string[];
  what: string;
  reading: string;
  proof: Exchange[];
  /** Set when a vulnerable finding was re-run and still got in — confirmed, not a one-off fluke. */
  verified?: boolean;
}

export type AttackEvent =
  | { t: "target"; base: string; mode: Mode }
  | { t: "probe"; id: string; label: string; about: string; impact: Impact }
  | { t: "finding"; finding: AttackFinding }
  | { t: "held"; id: string; label: string; impact: Impact; reason: string }
  | { t: "surface"; pages: number; endpoints: number; isPhx: boolean; notes: string[] }
  | { t: "done"; total: number; vulnerable: number; probes: number };

export const VERDICT_LABEL: Record<Verdict, string> = { vulnerable: "GOT IN", blocked: "blocked", inconclusive: "unclear", held: "held" };
/** Tailwind text colour per verdict, from the web theme's tokens. */
export const VERDICT_COLOR: Record<Verdict, string> = { vulnerable: "text-red", blocked: "text-green", inconclusive: "text-yellow", held: "text-dim" };
export const IMPACT_LABEL: Record<Impact, string> = { read: "reads data", write: "writes to the target", rce: "runs code" };

/** Worst (most dangerous) verdict first, so what got in is on top. */
export const VERDICT_ORDER: Verdict[] = ["vulnerable", "inconclusive", "held", "blocked"];

/** local (your own copy) or prod (a real target) from the URL; undefined while the URL is not valid. */
export function modeOf(url: string): Mode | undefined {
  try {
    const host = new URL(url).hostname.toLowerCase().replace(/^\[|\]$/g, "");
    return /^(localhost|127\.0\.0\.1|0\.0\.0\.0|::1)$/.test(host) ? "local" : "prod";
  } catch {
    return undefined;
  }
}
