/** The shapes the attacker streams from the engine (crates/security). The tab only renders this; the scope
 *  lock lives in Rust. Events arrive one by one over a Tauri channel. See @/lib/audit for Severity. */
import type { Severity } from "./audit";

export type Impact = "read" | "write" | "rce";
export type Verdict = "vulnerable" | "blocked" | "inconclusive";
export const VERDICT_ORDER: Verdict[] = ["vulnerable", "inconclusive", "blocked"];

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
  verified?: boolean;
}

export type Mode = "local" | "prod";

export type AttackEvent =
  | { t: "target"; base: string; mode: Mode }
  | { t: "probe"; id: string; label: string; about: string; impact: Impact }
  | { t: "finding"; finding: AttackFinding }
  | { t: "held"; id: string; label: string; impact: Impact; reason: string }
  | { t: "surface"; pages: number; endpoints: number; isPhx: boolean; notes: string[] }
  | { t: "coverage"; coverage: Coverage }
  | { t: "done"; total: number; vulnerable: number; probes: number };

const LOOPBACK = new Set(["localhost", "127.0.0.1", "0.0.0.0", "::1", "[::1]"]);
/** The mode follows the network: a loopback URL is your own copy, anything else is a real target. */
export function modeOf(url: string): Mode | undefined {
  try {
    const raw = /^https?:\/\//.test(url) ? url : `http://${url}`;
    return LOOPBACK.has(new URL(raw).hostname.toLowerCase()) ? "local" : "prod";
  } catch {
    return undefined;
  }
}

/** One cell of the coverage grid: what happened when an attack met a route. */
export type Cover = "got-in" | "blocked" | "unclear" | "untested" | "na";
export interface Route {
  method: string;
  path: string;
  params: string[];
}
/** Every route the crawler found (rows) against every parameter attack (columns), with a cell for each pair. */
export interface Coverage {
  columns: string[];
  routes: Route[];
  cells: Cover[][];
}

export const IMPACT_LABEL: Record<Impact, string> = { read: "reads data", write: "writes to the target", rce: "runs code" };
export const VERDICT_LABEL: Record<Verdict, string> = { vulnerable: "GOT IN", blocked: "blocked", inconclusive: "unclear" };
export const VERDICT_COLOR: Record<Verdict, string> = { vulnerable: "text-red", blocked: "text-green", inconclusive: "text-yellow" };
