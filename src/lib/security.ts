/**
 * Layer 1 of phx's security audit: read-only checks of a project's code. Three real tools, each run
 * exactly as the user could run it themselves (scripts/audit.ts), so a finding is always reproducible:
 *   - secrets: gitleaks, a key or password committed to git.
 *   - deps:    osv-scanner, a dependency with a known vulnerability (CVE/GHSA).
 *   - code:    semgrep, an insecure pattern in the code (SQL injection, XSS…).
 *
 * This file is pure: it defines the commands and parses each tool's JSON into Findings. Running the
 * binaries, reading the evidence from disk and masking secrets is the CLI's job. Tool output is DATA,
 * never instructions; a scanner can be wrong, so a Finding is a lead to confirm, not a verdict.
 */
import { compareVersions, whenAffected } from "./securityReport.js";

export type ScannerId = "secrets" | "deps" | "code";
export type Severity = "critical" | "high" | "medium" | "low" | "info";
export const SEVERITY_ORDER: Severity[] = ["critical", "high", "medium", "low", "info"];

export interface Finding {
  scanner: ScannerId;
  /** The tool's own rule id (RuleID, GHSA/CVE, check_id): what the user greps to learn more. */
  rule: string;
  severity: Severity;
  title: string;
  /** "app.js:5" for code, "lodash@4.17.4" for a dependency. */
  where: string;
  file?: string;
  line?: number;
  /** The package or the matched snippet; filled from disk by the CLI for code, masked there. */
  evidence: string;
  /** CVEs, CWEs, advisory ids: for the user to read the detail. */
  refs: string[];
  /** Stable across runs, so the same flaw is one ticket. */
  key: string;
  /** The tool's whole explanation: the rule's message, or the advisory's text (Markdown). */
  message?: string;
  /** How sure the rule says it is of itself. */
  confidence?: "low" | "medium" | "high";
  /** The advisory points to CISA's catalog of flaws used in real attacks. */
  exploited?: boolean;
  links?: string[];
  /** For a dependency: `fixed` is the first fixed version of the line in use, `manifest` the lockfile. */
  pkg?: { name: string; version: string; fixed?: string; dev: boolean; manifest?: string };
  /** For a dependency: when the flaw applies, in the advisory's words. */
  affected?: string;
  /** The code around the line, masked; filled from disk by the CLI. */
  context?: { from: number; lines: string[] };
  /** For a secret found in the git history: the commit that has it. */
  commit?: string;
}

/** The first fixed version for the installed one: an advisory lists one range for each line of versions. */
export function fixedVersion(vulnerability: any, name: string, version: string): string | undefined {
  const fixes: string[] = [];
  for (const a of arr(vulnerability?.affected)) {
    if (a.package?.name !== name) continue;
    for (const r of arr(a.ranges)) {
      if (r.type === "GIT") continue; // commits, not versions
      let from = "0";
      for (const e of arr(r.events)) {
        if (e.introduced !== undefined) from = String(e.introduced);
        else if (e.fixed !== undefined && compareVersions(from, version) <= 0 && compareVersions(version, String(e.fixed)) < 0) fixes.push(String(e.fixed));
      }
    }
  }
  return fixes.sort(compareVersions)[0];
}

/** The same rule can match twice on one line: that is one flaw. */
export function dedupe(findings: Finding[]): Finding[] {
  const seen = new Set<string>();
  return findings.filter((f) => {
    const id = `${f.key} ${f.pkg?.manifest ?? ""}`;
    return !seen.has(id) && !!seen.add(id);
  });
}

export interface Scanner {
  id: ScannerId;
  label: string;
  /** One line: what this tool looks for. */
  finds: string;
  bin: string;
  /** How to install it, shown when the binary is missing. */
  install: string;
  /** argv after the binary, for a target folder; writes JSON to stdout, or to the file in `reportTo`. */
  args: (target: string) => string[];
  /** When set, the tool writes its JSON to this path instead of stdout; the CLI passes a temp path. */
  reportTo?: (path: string) => string[];
  /** Turns the tool's JSON into findings; never throws on a shape it does not know. */
  parse: (stdout: string) => Finding[];
}

const sentence = (s: string) => (s.split(/(?<=[.!?])\s/)[0] ?? s).trim();
const num = (s: unknown) => (typeof s === "string" && /^\d/.test(s) ? Number.parseFloat(s) : NaN);

/** A CVSS base score (0–10) to a band; empty/unknown stays medium, never silently low. */
export function cvssBand(score: string | number | undefined): Severity {
  const n = typeof score === "number" ? score : num(score);
  if (Number.isNaN(n)) return "medium";
  return n >= 9 ? "critical" : n >= 7 ? "high" : n >= 4 ? "medium" : n > 0 ? "low" : "info";
}

const arr = (v: unknown): any[] => (Array.isArray(v) ? v : []);

export const SECRETS: Scanner = {
  id: "secrets",
  label: "Secrets",
  finds: "a key, token or password committed to git",
  bin: "gitleaks",
  install: "pacman -S gitleaks",
  // --redact so the raw output never carries the secret itself; the user sees it only by running it locally.
  // gitleaks writes its report to a file, not stdout; the CLI passes a temp path through reportTo.
  args: (target) => ["detect", "--source", target, "--report-format", "json", "--no-banner", "--redact", "--exit-code", "0"],
  reportTo: (path) => ["--report-path", path],
  parse(stdout) {
    let raw: any;
    try {
      raw = JSON.parse(stdout.slice(stdout.indexOf("[")));
    } catch {
      return [];
    }
    return arr(raw).map((f): Finding => ({
      scanner: "secrets",
      rule: String(f.RuleID ?? "secret"),
      severity: "high",
      title: sentence(String(f.Description ?? "Secret committed to git")),
      where: `${f.File}:${f.StartLine}`,
      file: String(f.File ?? ""),
      line: Number(f.StartLine) || undefined,
      evidence: String(f.Match ?? "").trim(),
      refs: [String(f.RuleID ?? "")].filter(Boolean),
      message: String(f.Description ?? ""),
      commit: f.Commit ? String(f.Commit) : undefined,
      key: String(f.Fingerprint ?? `${f.File}:${f.StartLine}:${f.RuleID}`),
    }));
  },
};

export const DEPS: Scanner = {
  id: "deps",
  label: "Dependencies",
  finds: "a dependency with a known vulnerability (CVE/GHSA)",
  bin: "osv-scanner",
  install: "pacman -S osv-scanner",
  // Offline: the vulnerability databases come here and are compared here. Without it, the names and versions
  // of the project's dependencies would go to osv.dev.
  args: (target) => ["scan", "source", "--offline", "--download-offline-databases", "--format", "json", "--recursive", target],
  parse(stdout) {
    let raw: any;
    try {
      raw = JSON.parse(stdout);
    } catch {
      return [];
    }
    const out: Finding[] = [];
    for (const result of arr(raw.results)) {
      for (const p of arr(result.packages)) {
        const pkg = p.package ?? {};
        const byId = new Map(arr(p.vulnerabilities).map((v: any) => [v.id, v]));
        // One group = one advisory cluster (an id and its aliases); avoids a finding per alias.
        for (const g of arr(p.groups)) {
          const id = arr(g.ids)[0];
          const v = byId.get(id) ?? {};
          const cwe = arr(v.database_specific?.cwe_ids);
          const fixed = fixedVersion(v, String(pkg.name), String(pkg.version));
          const groups = arr(p.dependency_groups);
          const links = arr(v.references).map((r: any) => String(r.url ?? "")).filter((u) => /^https?:/.test(u));
          // Pictures out: showing one would call a server of someone else.
          const details = String(v.details ?? "").replace(/!\[[^\]]*\](\([^)]*\)|\[[^\]]*\])/g, "");
          out.push({
            scanner: "deps",
            rule: String(id ?? "vuln"),
            severity: cvssBand(g.max_severity),
            title: sentence(String(v.summary ?? `${pkg.name} has a known vulnerability`)),
            where: `${pkg.name}@${pkg.version}`,
            evidence: `${pkg.ecosystem ?? ""} ${pkg.name}@${pkg.version}${fixed ? ` · fixed in ${fixed}` : " · no fixed version listed"}`.trim(),
            refs: [...new Set([...arr(g.aliases), String(id)])].filter(Boolean).concat(cwe),
            key: `${pkg.name}@${pkg.version}:${id}`,
            message: details,
            affected: whenAffected(details),
            exploited: links.some((u) => u.includes("cisa.gov/known-exploited")),
            links: links.slice(0, 3),
            pkg: {
              name: String(pkg.name),
              version: String(pkg.version),
              fixed,
              dev: groups.length > 0 && groups.every((x) => /^dev/.test(String(x))),
              manifest: result.source?.path ? String(result.source.path) : undefined,
            },
          });
        }
      }
    }
    return out;
  },
};

const SEMGREP_LEVEL: Record<string, Severity> = { ERROR: "high", WARNING: "medium", INFO: "low" };

export const CODE: Scanner = {
  id: "code",
  label: "Code",
  finds: "an insecure pattern in the code (SQL injection, XSS, hard-coded key…)",
  bin: "semgrep",
  // p/default (not auto) so nothing about the code is sent: auto needs metrics on; the rules still download.
  install: "pipx install semgrep",
  args: (target) => ["--config=p/default", "--json", "--quiet", "--metrics=off", "--disable-version-check", target],
  parse(stdout) {
    let raw: any;
    try {
      raw = JSON.parse(stdout);
    } catch {
      return [];
    }
    return arr(raw.results).map((r: any): Finding => {
      const meta = r.extra?.metadata ?? {};
      const line = Number(r.start?.line) || undefined;
      // "requires login" is semgrep redacting the snippet for registry rules: the CLI reads it from disk instead.
      const lines = String(r.extra?.lines ?? "");
      const rule = String(r.check_id ?? "rule").split(".").at(-1)!;
      return {
        scanner: "code",
        rule,
        severity: SEMGREP_LEVEL[String(r.extra?.severity)] ?? "medium",
        title: sentence(String(r.extra?.message ?? rule)),
        where: `${r.path}:${line ?? "?"}`,
        file: String(r.path ?? ""),
        line,
        evidence: /requires login/i.test(lines) ? "" : lines.trim(),
        refs: [...arr(meta.cwe), ...arr(meta.owasp)].map(String),
        key: `${r.path}:${line}:${rule}`,
        message: String(r.extra?.message ?? ""),
        confidence: ({ LOW: "low", MEDIUM: "medium", HIGH: "high" } as const)[String(meta.confidence) as "LOW"],
        links: arr(meta.references).map(String).filter((u) => /^https?:/.test(u)).slice(0, 3),
      };
    });
  },
};

export const SCANNERS: Scanner[] = [SECRETS, DEPS, CODE];

/** Hides anything that looks like a real secret, so a Finding (which may sync) never carries one. */
export function maskSecret(text: string): string {
  return text
    .replace(/\b(AKIA|ASIA)[A-Z0-9]{8,}/g, "$1…REDACTED")
    .replace(/\b(sk_live|sk_test|rk_live|xox[baprs]|ghp|gho|github_pat|glpat)[-_][A-Za-z0-9-]{6,}/g, "$1…REDACTED")
    .replace(/-----BEGIN[^-]+PRIVATE KEY-----[\s\S]*?(-----END[^-]+PRIVATE KEY-----|$)/g, "-----BEGIN PRIVATE KEY----- …REDACTED")
    .replace(/(^|["'=:\s])([A-Za-z0-9+/_-]{32,})(?=["'\s]|$)/g, (_, a, s) => `${a}${s.slice(0, 4)}…REDACTED`);
}

/** Orders findings for a report: worst first, then by where. */
export const bySeverity = (a: Finding, b: Finding) =>
  SEVERITY_ORDER.indexOf(a.severity) - SEVERITY_ORDER.indexOf(b.severity) || a.where.localeCompare(b.where);
