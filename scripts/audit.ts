/**
 * Layer 1 of the security audit, as a command the user runs exactly like the agent does:
 *   bun run scripts/audit.ts <folder>              a readable report
 *   bun run scripts/audit.ts <folder> --json       one JSON object at the end
 *   bun run scripts/audit.ts <folder> --ndjson      one JSON event per line, live (what the tab reads)
 *
 * It runs gitleaks, osv-scanner and semgrep on the folder and, for each finding, carries the exact
 * command that produced it (so you can run it yourself), the tool's own output, and where to look. The
 * report (src/lib/securityReport.ts) groups them and explains each subject with the advisory's text and
 * fixed rules; judging the code is the agent's job, kept separate. It never calls a model and sends no
 * code anywhere. "No findings" means these checks found nothing, not that the system is safe.
 */
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { isAbsolute, join, relative, resolve } from "node:path";
import { SCANNERS, type Finding, type ScannerId, bySeverity, dedupe, maskSecret } from "../src/lib/security.js";
import { PRIORITY_LABEL, type Report, buildReport, inTest, isSecret } from "../src/lib/securityReport.js";

/** What the audit reports as it runs, so a screen can show the work happening, not just the result. */
export type AuditEvent =
  | { t: "start"; scanner: ScannerId; label: string; finds: string; bin: string; version: string; command: string }
  | { t: "finding"; finding: Finding }
  | { t: "tool"; scanner: ScannerId; ms: number; count: number; note?: string }
  | { t: "missing"; scanner: ScannerId; label: string; finds: string; install: string }
  | { t: "report"; report: Report }
  | { t: "done"; total: number; high: number; tools: number };

async function run(bin: string, args: string[], cwd: string): Promise<{ out: string; err: string; code: number | null; ms: number }> {
  const t = Date.now();
  const p = Bun.spawn([bin, ...args], { cwd, stdin: "ignore", stdout: "pipe", stderr: "pipe", env: { ...process.env, PATH: `${process.env.HOME}/.local/bin:${process.env.PATH}` } });
  const [out, err] = await Promise.all([new Response(p.stdout).text(), new Response(p.stderr).text()]);
  return { out, err, code: await p.exited, ms: Date.now() - t };
}

const q = (s: string) => (/[^\w./:@=-]/.test(s) ? `'${s.replaceAll("'", "'\\''")}'` : s);

const AROUND = 3;

/** Makes a finding's path relative to the folder, fills the code snippet from disk, and masks secrets. */
function localize(f: Finding, dir: string): Finding {
  if (f.pkg?.manifest) f = { ...f, pkg: { ...f.pkg, manifest: relative(dir, f.pkg.manifest) || f.pkg.manifest } };
  if (!f.file) return { ...f, evidence: maskSecret(f.evidence) };
  const abs = isAbsolute(f.file) ? f.file : join(dir, f.file);
  const rel = relative(dir, abs) || f.file;
  let evidence = f.evidence;
  let context: Finding["context"];
  if (f.line && f.scanner !== "secrets") {
    try {
      const lines = readFileSync(abs, "utf8").split(/\r?\n/);
      evidence ||= lines[f.line - 1]?.trim() ?? "";
      const from = Math.max(1, f.line - AROUND);
      // Never the code around a secret: the value may go on in the next lines.
      if (!isSecret(f)) context = { from, lines: maskSecret(lines.slice(from - 1, f.line + AROUND).map((l) => l.slice(0, 240)).join("\n")).split("\n") };
    } catch {
      /* the file moved: no snippet */
    }
  }
  // A key has any format: on its line, every quoted text is hidden.
  if (isSecret(f)) evidence = evidence.replace(/(["'`])(?:(?!\1).){4,}\1/g, "$1…REDACTED$1");
  return { ...f, file: rel, where: `${rel}:${f.line ?? "?"}`, evidence: maskSecret(evidence), context };
}

/**
 * Runs every tool in turn against `dir`, reporting each step through `emit` as it happens: which tool
 * started and with what command, each finding, and how the tool ended. The caller decides what to do
 * with the stream (print it live, collect it, render a report).
 */
export async function runAudit(dir: string, emit: (e: AuditEvent) => void): Promise<void> {
  let total = 0;
  let high = 0;
  let tools = 0;
  const all: Finding[] = [];
  for (const s of SCANNERS) {
    const bin = Bun.which(s.bin) ?? Bun.which(s.bin, { PATH: `${process.env.HOME}/.local/bin` });
    if (!bin) {
      emit({ t: "missing", scanner: s.id, label: s.label, finds: s.finds, install: s.install });
      continue;
    }
    tools++;
    let args = s.args(dir);
    // gitleaks needs a git repo; on a plain folder, scan the files as they are.
    if (s.id === "secrets" && !existsSync(join(dir, ".git"))) args = [...args, "--no-git"];
    // Some tools write their JSON to a file, not stdout: give them a temp path and read it back.
    let tmp = "";
    if (s.reportTo) {
      tmp = join(mkdtempSync(join(tmpdir(), "phx-audit-")), "report.json");
      args = [...args, ...s.reportTo(tmp)];
    }
    const version = (await run(s.bin, s.bin === "gitleaks" ? ["version"] : ["--version"], dir).catch(() => undefined))?.out.trim().split("\n")[0] ?? "";
    // The command the user can paste: the temp report path shown as a stable name.
    const shown = tmp ? args.map((a) => (a === tmp ? "report.json" : a)) : args;
    emit({ t: "start", scanner: s.id, label: s.label, finds: s.finds, bin: s.bin, version, command: `${q(s.bin)} ${shown.map(q).join(" ")}${tmp ? "   # then: cat report.json" : ""}` });

    const { out, err, code, ms } = await run(s.bin, args, dir);
    let json = out;
    if (tmp) {
      json = existsSync(tmp) ? readFileSync(tmp, "utf8") : "";
      rmSync(tmp, { recursive: true, force: true });
    }
    const found = dedupe(s.parse(json).map((f) => localize(f, dir))).sort(bySeverity);
    all.push(...found);
    for (const finding of found) {
      emit({ t: "finding", finding });
      total++;
      if (finding.severity === "critical" || finding.severity === "high") high++;
    }
    // A tool that failed checked nothing: "0 findings" would read as clean.
    const note = !found.length && code ? `exited ${code}: ${err.trim().split("\n").at(-1) ?? ""}` : undefined;
    if (note) tools--;
    emit({ t: "tool", scanner: s.id, ms, count: found.length, note });
  }
  emit({ t: "report", report: buildReport(dir, all) });
  emit({ t: "done", total, high, tools });
}

const BADGE: Record<Finding["severity"], string> = { critical: "CRIT", high: "HIGH", medium: "MED ", low: "LOW ", info: "INFO" };

/** Breaks a text in lines of about 100 columns. */
function wrap(text: string, indent = "   "): string {
  const out: string[] = [];
  let row = "";
  for (const word of text.split(/\s+/)) {
    if (row && indent.length + row.length + word.length > 100) {
      out.push(row);
      row = "";
    }
    row += `${row ? " " : ""}${word}`;
  }
  return [...out, row].map((l) => indent + l).join("\n");
}

async function main() {
  const mode = process.argv.includes("--ndjson") ? "ndjson" : process.argv.includes("--json") ? "json" : "text";
  const arg = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? ".";
  const dir = resolve(isAbsolute(arg) ? arg : join(process.cwd(), arg));
  if (!existsSync(dir) || !statSync(dir).isDirectory()) {
    console.error(`audit: not a folder: ${dir}`);
    process.exit(2);
  }

  if (mode === "ndjson") {
    await runAudit(dir, (e) => console.log(JSON.stringify(e)));
    return;
  }

  const events: AuditEvent[] = [];
  await runAudit(dir, (e) => events.push(e));

  const report = events.flatMap((e) => (e.t === "report" ? [e.report] : []))[0];

  if (mode === "json") {
    const findings = events.flatMap((e) => (e.t === "finding" ? [e.finding] : []));
    const missing = events.flatMap((e) => (e.t === "missing" ? [e.scanner] : []));
    console.log(JSON.stringify({ dir, findings, missing, report: report && { ...report, topics: report.topics.map(({ findings: list, ...t }) => ({ ...t, findings: list.map((f) => f.key) })) } }, null, 2));
    return;
  }

  const line = (s = "") => console.log(s);
  line(`Security audit (layer 1 · read-only) of ${dir}`);
  line("Three tools look at the code. Run their commands, below, yourself to confirm what they found.");
  line("A scanner can be wrong, so treat each one as a lead to check, not a verdict.");
  for (const e of events) {
    if (e.t === "start") {
      line(`\n═══ ${e.label.toUpperCase()} · ${e.finds}`);
      line(`    command:  ${e.command}`);
    } else if (e.t === "tool") {
      line(`    tool:     ${e.scanner} · ${(e.ms / 1000).toFixed(1)}s · ${e.count} finding(s)`);
      if (e.note) line(`    NOT CHECKED: the tool ${e.note}`);
    }
  }
  if (report) {
    line(`\n${wrap(report.summary, "")}`);
    let last = "";
    for (const [i, t] of report.topics.entries()) {
      if (t.priority !== last) line(`\n═══ ${PRIORITY_LABEL[t.priority].toUpperCase()}`);
      last = t.priority;
      line(`\n${i + 1}. [${BADGE[t.severity].trim()}] ${t.title}`);
      line(wrap(`Why here: ${t.because}`));
      line(wrap(`What it is: ${t.what}`));
      line(wrap(`What to do: ${t.fix}`));
      line(wrap(`To confirm: ${t.confirm}`));
      line(`   Found by the tool (${t.findings.length}):`);
      for (const f of t.findings) {
        line(`   - ${f.pkg ? `${f.title} [${BADGE[f.severity].trim()}]` : `${f.where}${inTest(f) ? " (test)" : ""}`}`);
        if (f.affected) line(wrap(`When it applies: ${f.affected.replace(/\s+/g, " ")}`, "       "));
        if (f.evidence) line(`       tool saw: ${f.evidence.slice(0, 200)}`);
        if (f.commit) line(`       commit: ${f.commit.slice(0, 12)}`);
        line(`       rule: ${[...new Set([f.rule, ...f.refs])].slice(0, 4).join(" · ")}`);
      }
    }
  }
  const missing = events.flatMap((e) => (e.t === "missing" ? [e] : []));
  if (missing.length) {
    line("\n─── NOT CHECKED (tool not installed) ───");
    for (const e of missing) line(`    ${e.label}: ${e.finds}\n           install: ${e.install}`);
  }
  const done = events.find((e) => e.t === "done");
  if (done?.t === "done") {
    line(`\n─── SUMMARY ───`);
    line(`    ${done.total} finding(s)${done.total ? `, ${done.high} high or critical` : ""} from ${done.tools} tool(s).`);
    line(`    This is not a clean bill of health: it means these checks found ${done.total}. Logic flaws and`);
    line(`    anything the tools do not cover are not tested here. Confirm each finding before acting on it.`);
  }
}

await main();
