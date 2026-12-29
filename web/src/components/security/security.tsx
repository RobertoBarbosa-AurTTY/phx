"use client";

import { useRouter } from "next/navigation";
import { useMemo, useState } from "react";
import { type AuditEvent, type Finding, PRIORITIES, SEVERITY_ORDER, SEV_COLOR, SEV_LABEL, type ScannerId, type Topic } from "@/lib/audit";
import { DRAFT } from "@/lib/draft";
import { Prose } from "../chat/markdown";
import { useEngine } from "../use-engine";
import { PageFrame } from "../page-frame";
import dynamic from "next/dynamic";

// Loaded on demand: the Audit page stays as light to compile and ship as before; Attack arrives when picked.
const AttackView = dynamic(() => import("./attack").then((m) => m.AttackView), {
  ssr: false,
  loading: () => <p className="flex-1 p-6 text-sm text-dim">Loading the attacker…</p>,
});

const MODES = [
  { id: "audit", label: "Audit", badge: "read-only · layer 1", tone: "green" },
  { id: "attack", label: "Attack", badge: "live target · layer 2", tone: "red" },
] as const;
type Mode = (typeof MODES)[number]["id"];

/**
 * The security tab has two modes: Audit (layer 1) reads the code of a folder; Attack (layer 2) sends real
 * requests to a running target and tries to break in. The toggle picks which; each is its own panel.
 */
export function SecurityPage() {
  const [mode, setMode] = useState<Mode>("audit");
  const m = MODES.find((x) => x.id === mode)!;
  return (
    <PageFrame
      current="/security"
      tools={
        <div className="flex items-center gap-2">
          <div className="flex rounded-full border border-line bg-panel p-0.5 text-xs">
            {MODES.map((x) => (
              <button key={x.id} onClick={() => setMode(x.id)} aria-pressed={mode === x.id} className={`rounded-full px-3 py-1 ${mode === x.id ? "bg-accent font-bold text-bg" : "text-dim hover:text-text"}`}>
                {x.label}
              </button>
            ))}
          </div>
          <span className={`flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs ${m.tone === "green" ? "border-green/40 bg-green/10 text-green" : "border-red/40 bg-red/10 text-red"}`}>
            <span aria-hidden>●</span> {m.badge}
          </span>
        </div>
      }
    >
      {mode === "audit" ? <AuditView /> : <AttackView />}
    </PageFrame>
  );
}

const MAIN = "rounded bg-accent px-4 py-2 text-center font-bold text-bg disabled:opacity-40";
const FIELD = "w-full rounded border border-line bg-panel px-3 py-2 font-mono text-sm outline-none placeholder:text-dim focus:border-accent";
const SCANNERS: { id: ScannerId; label: string }[] = [
  { id: "secrets", label: "Secrets" },
  { id: "deps", label: "Dependencies" },
  { id: "code", label: "Code" },
];

/**
 * The security tab: point it at a folder (a local copy of the system) and watch the tools work and the
 * flaws arrive. At the end the raw list gives place to the report made by the engine: subjects sorted by
 * what to do first, each with the exact command that found it. A lead to confirm, never a verdict.
 */
function AuditView() {
  const { state } = useEngine();
  const [target, setTarget] = useState(state?.tab?.cwd ?? "");
  const [events, setEvents] = useState<AuditEvent[]>([]);
  const [running, setRunning] = useState(false);
  const [picked, setPicked] = useState<string>();
  const [problem, setProblem] = useState<string>();

  const findings = useMemo(() => {
    const list = events.flatMap((e) => (e.t === "finding" ? [e.finding] : []));
    return [...list].sort((a, b) => SEVERITY_ORDER.indexOf(a.severity) - SEVERITY_ORDER.indexOf(b.severity) || a.where.localeCompare(b.where));
  }, [events]);
  const report = events.flatMap((e) => (e.t === "report" ? [e.report] : []))[0];
  const topic = report?.topics.find((t) => t.id === picked);
  const startOf = (s: ScannerId) => events.find((e) => e.t === "start" && e.scanner === s);
  const toolOf = (s: ScannerId) => events.find((e) => e.t === "tool" && e.scanner === s);
  const missingOf = (s: ScannerId) => events.find((e) => e.t === "missing" && e.scanner === s);
  const done = events.find((e) => e.t === "done");

  async function run() {
    setEvents([]);
    setPicked(undefined);
    setProblem(undefined);
    setRunning(true);
    try {
      const res = await fetch("/api/security/audit", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ cwd: target }) });
      if (!res.ok || !res.body) {
        const msg = await res.json().catch(() => ({ error: "Could not start the audit." }));
        setProblem(msg.error ?? "Could not start the audit.");
        return;
      }
      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";
      let ended = false;
      for (;;) {
        const { value, done: fin } = await reader.read();
        if (fin) break;
        buffer += decoder.decode(value, { stream: true });
        const lines = buffer.split("\n");
        buffer = lines.pop() ?? "";
        const parsed = lines.filter(Boolean).map((l) => JSON.parse(l) as AuditEvent);
        for (const e of parsed) {
          if (e.t === "done") ended = true;
          if (e.t === "report") setPicked(e.report.topics[0]?.id);
        }
        if (parsed.length) setEvents((prev) => [...prev, ...parsed]);
      }
      if (!ended) setProblem("The audit stopped before the end: what is below is incomplete.");
    } catch {
      setProblem("The audit was cut before the end: what is below is incomplete.");
    } finally {
      setRunning(false);
    }
  }

  return (
    <div className="flex min-h-0 flex-1">
        {/* Target + tools */}
        <aside className="flex w-64 shrink-0 flex-col gap-3 overflow-auto border-r border-line p-4">
          <div>
            <span className="mb-1 block text-[11px] tracking-wide text-dim uppercase">Folder to audit</span>
            <input value={target} onChange={(e) => setTarget(e.target.value)} spellCheck={false} placeholder="~/projects/app" className={FIELD} />
          </div>
          <button onClick={run} disabled={running} className={MAIN}>
            {running ? "Scanning…" : "▶ Run audit"}
          </button>
          <div className="mt-1 flex flex-col gap-1.5">
            {SCANNERS.map(({ id, label }) => {
              const missing = missingOf(id);
              const started = startOf(id);
              const tool = toolOf(id);
              const count = tool?.t === "tool" ? tool.count : undefined;
              const failed = tool?.t === "tool" ? tool.note : undefined;
              const status = missing ? "not installed" : failed ? "not checked" : tool ? `${count} found` : started ? "scanning…" : running ? "waiting" : "—";
              const live = started && !tool && !missing;
              return (
                <div key={id} title={failed} className="flex items-center justify-between rounded border border-line bg-panel px-2.5 py-1.5 text-sm">
                  <span className={missing ? "text-dim line-through" : ""}>{label}</span>
                  <span className={`text-xs ${live ? "text-accent" : failed ? "text-yellow" : count ? "text-red" : "text-dim"}`}>{live ? "scanning…" : status}</span>
                </div>
              );
            })}
          </div>
          <p className="mt-auto rounded border border-yellow/30 bg-yellow/5 p-2.5 text-xs leading-relaxed text-yellow">
            Reads the code only; it runs nothing. A work system needs the company's written authorization. "No findings" ≠ safe — confirm each one.
          </p>
        </aside>

        {/* Findings arriving */}
        <div className="min-w-0 flex-1 overflow-auto p-4">
          {problem && (
            <p role="alert" className="mb-3 rounded border border-yellow/30 bg-yellow/5 p-2.5 text-sm text-yellow">
              {problem}
            </p>
          )}
          {!events.length && !problem && !running && <p className="mt-10 text-center text-sm text-dim">Point at a folder and press Run audit. The tools work here and, at the end, the report says what to do first.</p>}
          {report ? (
            <>
              <p className="mb-1 leading-relaxed">{report.summary}</p>
              {done?.t === "done" && done.tools < SCANNERS.length && <p className="text-sm text-yellow">Only {done.tools} of {SCANNERS.length} checks ran: see on the left what is missing.</p>}
              {PRIORITIES.map(({ id, label, hint }) => {
                const topics = report.topics.filter((t) => t.priority === id);
                if (!topics.length) return null;
                return (
                  <section key={id} className="mt-6">
                    <h2 className="font-bold text-white">
                      {label} <span className="font-normal text-dim">· {topics.length}</span>
                    </h2>
                    <p className="mb-2 text-xs text-dim">{hint}</p>
                    <ul className="flex flex-col gap-1.5">
                      {topics.map((t) => (
                        <li key={t.id}>
                          <Row
                            severity={t.severity}
                            title={t.title}
                            note={`${t.findings.length} ${t.findings[0]?.pkg ? "published flaw" : "place"}${t.findings.length > 1 ? "s" : ""} · ${t.because}`}
                            on={t.id === picked}
                            onPick={() => setPicked(t.id)}
                          />
                        </li>
                      ))}
                    </ul>
                  </section>
                );
              })}
            </>
          ) : (
            <ul className="flex flex-col gap-1.5">
              {findings.map((f) => (
                <li key={`${f.key} ${f.pkg?.manifest ?? ""}`}>
                  <Row severity={f.severity} title={f.title} note={f.where} />
                </li>
              ))}
            </ul>
          )}
          {running && <p className="mt-3 animate-pulse text-sm text-accent">Scanning…</p>}
        </div>

        {topic && report && (
          <TopicDetail
            key={topic.id}
            topic={topic}
            dir={report.dir}
            command={[...new Set(topic.findings.map((f) => f.scanner))].flatMap((id) => events.flatMap((e) => (e.t === "start" && e.scanner === id ? [e.command] : []))).join("\n\n")}
          />
        )}
      </div>
  );
}

const H = "mt-5 mb-1.5 text-[11px] tracking-widest text-dim uppercase";
const BOX = "rounded border border-line bg-bg px-3 py-2 font-mono text-xs leading-relaxed break-words whitespace-pre-wrap";
const LINK = "break-all text-blue hover:underline";

function Row({ severity, title, note, on, onPick }: { severity: Finding["severity"]; title: string; note: string; on?: boolean; onPick?: () => void }) {
  return (
    <button
      onClick={onPick}
      disabled={!onPick}
      aria-pressed={onPick ? !!on : undefined}
      className={`flex w-full items-start gap-3 rounded border px-3 py-2 text-left ${on ? "border-accent bg-selected" : "border-line bg-panel"} ${onPick && !on ? "hover:bg-selected" : ""}`}
    >
      <span className={`mt-0.5 w-8 shrink-0 font-mono text-[11px] font-bold ${SEV_COLOR[severity]}`}>{SEV_LABEL[severity]}</span>
      <span className="min-w-0">
        <span className="block">{title}</span>
        <span className="mt-0.5 block text-xs leading-relaxed text-dim">{note}</span>
      </span>
    </button>
  );
}

/** What the chat receives: where to look and the question, never the text of the advisory, which someone else wrote. */
function question(topic: Topic, dir: string): string {
  const places = [...new Set(topic.findings.map((f) => (f.pkg ? `${f.where} ${f.rule}` : `${f.where} (${f.rule})`)))];
  const shown = places.slice(0, 20).map((p) => `- ${p}`).join("\n");
  return `Review this finding of the security audit of ${dir}: ${topic.title}.\n${shown}${places.length > 20 ? `\n- and ${places.length - 20} more` : ""}\n\nOpen the code and tell me, for each place, whether it is a real flaw or a false alarm and why. ${topic.confirm} Then propose the fix, and wait for my ok before changing any file.`;
}

/** One subject, in the order a person asks: what is it, does it affect me, what do I do, where, and how do you know. */
function TopicDetail({ topic, dir, command }: { topic: Topic; dir: string; command: string }) {
  const router = useRouter();
  const deps = topic.findings.some((f) => f.pkg);
  const rules = [...new Set(topic.findings.flatMap((f) => [f.rule, ...f.refs]))];
  const links = [...new Set(topic.findings.flatMap((f) => (f.pkg ? [] : (f.links ?? []))))];
  const messages = deps ? [] : [...new Set(topic.findings.flatMap((f) => f.message || []))];
  return (
    <aside aria-label="Finding" className="w-[36rem] max-w-[50%] shrink-0 overflow-auto border-l border-line p-4 text-sm leading-relaxed">
      <div className="flex items-start gap-2">
        <span className={`mt-1 font-mono text-xs font-bold ${SEV_COLOR[topic.severity]}`}>{SEV_LABEL[topic.severity]}</span>
        <h2 className="text-base font-bold text-white">{topic.title}</h2>
      </div>
      <p className="mt-1 text-dim">{topic.because}</p>

      <h3 className={H}>What it is</h3>
      <p>{topic.what}</p>

      <h3 className={H}>What to do</h3>
      <p className="rounded border-l-2 border-green bg-panel px-3 py-2">{topic.fix}</p>

      <h3 className={H}>Is it real here?</h3>
      <p className="rounded border-l-2 border-yellow bg-panel px-3 py-2">{topic.confirm}</p>
      <button
        onClick={() => {
          sessionStorage.setItem(DRAFT, question(topic, dir));
          router.push("/");
        }}
        className="mt-2 rounded border border-accent px-3 py-1.5 text-accent hover:bg-selected"
      >
        Review it in the chat
      </button>
      <span className="ml-3 text-xs text-dim">Writes the question; you send it.</span>

      <h3 className={H}>{deps ? "Published flaws" : "Where"} · {topic.findings.length}</h3>
      <ul className="flex flex-col gap-3">
        {topic.findings.map((f, i) => (
          <li key={i} className="rounded border border-line bg-panel p-3">
            {f.pkg ? <Advisory finding={f} /> : <Place finding={f} />}
          </li>
        ))}
      </ul>

      <details className="mt-5">
        <summary className="cursor-pointer text-[11px] tracking-widest text-dim uppercase">How it was found</summary>
        <p className="mt-2 mb-1 text-xs text-dim">Run it yourself to confirm:</p>
        <div className={BOX}>{command || "—"}</div>
        {messages.map((m) => (
          <div key={m}>
            <p className="mt-3 mb-1 text-xs text-dim">In the tool's words:</p>
            <div className={BOX}>{m}</div>
          </div>
        ))}
        <p className="mt-3 text-xs text-dim">{rules.join(" · ")}</p>
        {links.map((u) => (
          <a key={u} href={u} target="_blank" rel="noreferrer" className={`mt-1 block text-xs ${LINK}`}>
            {u}
          </a>
        ))}
      </details>
    </aside>
  );
}

function Advisory({ finding: f }: { finding: Finding }) {
  return (
    <>
      <p>
        <span className={`mr-2 font-mono text-[11px] font-bold ${SEV_COLOR[f.severity]}`}>{SEV_LABEL[f.severity]}</span>
        <b>{f.title}</b>
      </p>
      <p className="mt-1 text-xs text-dim">
        {f.pkg?.fixed ? `fixed in ${f.pkg.fixed}` : "no fixed version listed"}
        {f.pkg?.manifest && ` · ${f.pkg.manifest}`}
        {f.exploited && <span className="text-red"> · used in real attacks (CISA)</span>}
      </p>
      {f.affected && (
        <>
          <p className="mt-2 text-xs text-dim">When it applies, in the advisory's words:</p>
          <Prose text={f.affected} />
        </>
      )}
      {f.message && f.message !== f.affected && (
        <details className="mt-2">
          <summary className="cursor-pointer text-xs text-dim">Whole advisory</summary>
          <Prose text={f.message} />
        </details>
      )}
      {f.links?.[0] && (
        <a href={f.links[0]} target="_blank" rel="noreferrer" className={`mt-2 block text-xs ${LINK}`}>
          {f.rule}
        </a>
      )}
    </>
  );
}

function Place({ finding: f }: { finding: Finding }) {
  return (
    <>
      <p className="font-mono text-xs break-all">
        {f.where}
        {f.commit && <span className="text-dim"> · commit {f.commit.slice(0, 10)}</span>}
      </p>
      {f.context ? (
        <pre className="mt-2 rounded bg-bg py-2 font-mono text-xs leading-relaxed">
          {f.context.lines.map((l, i) => {
            const n = f.context!.from + i;
            return (
              <div key={n} className={`flex px-3 ${n === f.line ? "bg-red/15 text-white" : "text-dim"}`}>
                <span className="mr-3 w-8 shrink-0 text-right opacity-60 select-none">{n}</span>
                <span className="min-w-0 break-words whitespace-pre-wrap">{l}</span>
              </div>
            );
          })}
        </pre>
      ) : (
        f.evidence && <div className={`mt-2 ${BOX}`}>{f.evidence}</div>
      )}
    </>
  );
}
