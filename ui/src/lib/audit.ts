/** The shapes the audit streams from the engine (crates/security). The tab only renders this; the finding, the
 *  grouping and the scope lock live in Rust. The `t`-tagged events arrive one by one over a Tauri channel. */

export type ScannerId = "secrets" | "deps" | "code";
export type Severity = "critical" | "high" | "medium" | "low" | "info";
export const SEVERITY_ORDER: Severity[] = ["critical", "high", "medium", "low", "info"];

export interface Finding {
  scanner: ScannerId;
  rule: string;
  severity: Severity;
  title: string;
  where: string;
  file?: string;
  line?: number;
  evidence: string;
  refs: string[];
  key: string;
  message?: string;
  confidence?: "low" | "medium" | "high";
  exploited?: boolean;
  links?: string[];
  pkg?: { name: string; version: string; fixed?: string; dev: boolean; manifest?: string };
  affected?: string;
  context?: { from: number; lines: string[] };
  commit?: string;
}

export type Priority = "fix" | "check" | "last";
export const PRIORITIES: { id: Priority; label: string; hint: string }[] = [
  { id: "fix", label: "Fix first", hint: "What to do is known: do it." },
  { id: "check", label: "Confirm in the code", hint: "May be real or a false alarm: each one brings the question that decides it." },
  { id: "last", label: "Look at last", hint: "Unlikely to matter, but shown so that you decide." },
];
export interface Topic {
  id: string;
  priority: Priority;
  because: string;
  severity: Severity;
  title: string;
  what: string;
  fix: string;
  confirm: string;
  findings: Finding[];
}
export interface Report {
  dir: string;
  summary: string;
  topics: Topic[];
}

export type AuditEvent =
  | { t: "start"; scanner: ScannerId; label: string; finds: string; bin: string; version: string; command: string }
  | { t: "finding"; finding: Finding }
  | { t: "tool"; scanner: ScannerId; ms: number; count: number; note?: string }
  | { t: "missing"; scanner: ScannerId; label: string; finds: string; install: string }
  | { t: "report"; report: Report }
  | { t: "done"; total: number; high: number; tools: number }
  | { t: "refused"; reason: string };

export const SEV_LABEL: Record<Severity, string> = { critical: "CRIT", high: "HIGH", medium: "MED", low: "LOW", info: "INFO" };
/** Tailwind text colour per severity, from the theme's tokens. */
export const SEV_COLOR: Record<Severity, string> = {
  critical: "text-red",
  high: "text-red",
  medium: "text-yellow",
  low: "text-blue",
  info: "text-dim",
};
