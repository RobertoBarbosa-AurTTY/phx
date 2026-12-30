import { useMemo, useState } from "react";
import * as api from "@/lib/api";
import { type AuditEvent, type Finding, PRIORITIES, type Priority, SEVERITY_ORDER, SEV_COLOR, SEV_LABEL, type ScannerId, type Topic } from "@/lib/audit";
import { DRAFT } from "@/lib/draft";
import { push } from "@/lib/router";
import { CopyButton, Prose } from "../chat/markdown";
import { PageFrame } from "../page-frame";
import { useEngine } from "../use-engine";
import { AttackView } from "./attack";

const MODES = [
  { id: "audit", label: "Audit", badge: "read-only · layer 1", tone: "green" },
  { id: "attack", label: "Attack", badge: "live target · layer 2", tone: "red" },
] as const;
type SecMode = (typeof MODES)[number]["id"];

/**
 * The security tab has two modes: Audit (layer 1) reads the code of a folder; Attack (layer 2) sends real requests to
 * a running target and tries to break in. The toggle picks which; each is its own panel.
 */
export function SecurityPage() {
  const [mode, setMode] = useState<SecMode>("audit");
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

const MAIN = "h-10 rounded-lg bg-accent px-5 font-bold whitespace-nowrap text-bg disabled:opacity-40";
const TOOL = "flex h-10 items-center gap-2 rounded-lg border border-line px-3 text-[13px] whitespace-nowrap";
const LABEL = "text-[11px] font-bold tracking-widest text-dim uppercase";
const PILL = "shrink-0 rounded-full border border-line px-2.5 py-0.5 text-[11px]";
const SCANNERS: { id: ScannerId; label: string }[] = [
  { id: "secrets", label: "Secrets" },
  { id: "deps", label: "Dependencies" },
  { id: "code", label: "Code" },
];

/**
 * Point it at a folder (a local copy of the system) and watch the tools work and the flaws arrive. At the end the raw
 * list gives place to the report: subjects sorted by what to do first, each with the exact command that found it. A
 * lead to confirm, never a verdict.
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

  async function run() {
    setEvents([]);
    setPicked(undefined);
    setProblem(undefined);
    setRunning(true);
    const seen: AuditEvent[] = [];
    try {
      await api.audit(target, (e) => {
        if (e.t === "refused") setProblem(e.reason);
        if (e.t === "report") setPicked(e.report.topics[0]?.id);
        seen.push(e);
        setEvents((prev) => [...prev, e]);
      });
      if (!seen.some((e) => e.t === "done" || e.t === "refused")) setProblem("The audit stopped before the end: what is below is incomplete.");
    } catch (e) {
      setProblem(api.messageOf(e));
    } finally {
      setRunning(false);
    }
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* Folder + the three checks */}
      <div className="flex flex-wrap items-center gap-2.5 border-b border-line bg-panel px-6 py-3.5">
        <span className={LABEL}>Folder</span>
        <div className="flex h-10 min-w-72 flex-1 items-center gap-2 rounded-lg border border-line bg-bg pr-2 pl-3 focus-within:border-accent">
          <input value={target} onChange={(e) => setTarget(e.target.value)} aria-label="Folder to audit" spellCheck={false} placeholder="~/projects/app" className="min-w-0 flex-1 bg-transparent font-mono text-sm text-white outline-none placeholder:text-dim" />
          <span className="shrink-0 rounded-full border border-green/40 bg-green/10 px-2.5 py-0.5 text-[11px] text-green">
            <span aria-hidden>●</span> reads only, runs nothing
          </span>
        </div>
        {SCANNERS.map(({ id, label }) => {
          const missing = missingOf(id);
          const tool = toolOf(id);
          const count = tool?.t === "tool" ? tool.count : undefined;
          const failed = tool?.t === "tool" ? tool.note : undefined;
          const live = startOf(id) && !tool && !missing;
          const status = missing ? "not installed" : failed ? "not checked" : tool ? String(count) : live ? "scanning…" : running ? "waiting" : "—";
          return (
            <div key={id} title={failed} className={TOOL}>
              <span className={missing ? "text-dim line-through" : ""}>{label}</span>
              <span className={`${PILL} ${live ? "animate-pulse text-accent" : failed ? "text-yellow" : count ? "text-red" : "text-dim"}`}>{status}</span>
            </div>
          );
        })}
        <button onClick={run} disabled={running} className={MAIN}>
          {running ? "Scanning…" : events.length ? "▶ Run audit again" : "▶ Run audit"}
        </button>
      </div>

      {problem && (
        <p role="alert" className="mx-6 mt-4 rounded-lg border border-yellow/30 bg-yellow/5 p-3 text-sm text-yellow">
          {problem}
        </p>
      )}

      {events.length || running ? (
        <>
          <Summary events={events} found={findings.length} running={running} incomplete={!!problem} />
          <div className="flex min-h-0 flex-1 gap-4 px-6 py-5">
            <div className="min-w-0 flex-1 overflow-auto">
              {report ? (
                PRIORITIES.map(({ id, label, hint }) => {
                  const topics = report.topics.filter((t) => t.priority === id);
                  if (!topics.length) return null;
                  return (
                    <section key={id} className="mb-5">
                      <h3 className={`mb-2 ${LABEL}`}>
                        {label} · {topics.length} <span className="ml-2 font-normal tracking-normal normal-case">{hint}</span>
                      </h3>
                      <ul className="flex flex-col gap-2">
                        {topics.map((t) => (
                          <li key={t.id}>
                            <Row
                              priority={t.priority}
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
                })
              ) : (
                <ul className="flex flex-col gap-2">
                  {findings.map((f) => (
                    <li key={`${f.key} ${f.pkg?.manifest ?? ""}`}>
                      <Row severity={f.severity} title={f.title} note={f.where} />
                    </li>
                  ))}
                </ul>
              )}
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
        </>
      ) : (
        !problem && (
          <div className="mx-auto mt-12 max-w-xl px-6 text-center text-sm leading-relaxed text-dim">
            <p>Point at a folder and press Run audit. The tools work here and, at the end, the report says what to do first.</p>
            <p className="mt-5 rounded-lg border border-yellow/30 bg-yellow/5 p-3 text-left text-xs text-yellow">
              Reads the code only; it runs nothing. A work system needs the company&apos;s written authorization. &quot;No findings&quot; is not the same as safe — confirm each one.
            </p>
          </div>
        )
      )}
    </div>
  );
}

/** The answer first: what to do first, how much there is, and which check did not run. */
function Summary({ events, found, running, incomplete }: { events: AuditEvent[]; found: number; running: boolean; incomplete: boolean }) {
  const report = events.flatMap((e) => (e.t === "report" ? [e.report] : []))[0];
  const done = events.flatMap((e) => (e.t === "done" ? [e] : []))[0];
  const of = (p: Priority) => report?.topics.filter((t) => t.priority === p).length ?? 0;
  const [fix, check, last] = [of("fix"), of("check"), of("last")];
  const subjects = (n: number) => `${n} subject${n > 1 ? "s" : ""}`;
  const left = SCANNERS.flatMap(({ id, label }) => {
    if (events.some((e) => e.t === "missing" && e.scanner === id)) return [`${label} (not installed)`];
    return events.some((e) => e.t === "tool" && e.scanner === id && e.note) ? [`${label} (failed)`] : [];
  });
  const partial = !!done && done.tools < SCANNERS.length;
  const live = SCANNERS.filter(({ id }) => events.some((e) => e.t === "start" && e.scanner === id) && !events.some((e) => (e.t === "tool" || e.t === "missing") && e.scanner === id));

  const [tag, color, headline] = running
    ? ["Scanning…", "text-accent", live.length ? `Running: ${live.map((x) => x.label).join(", ")}` : "Starting the checks"]
    : incomplete
      ? ["Incomplete", "text-yellow", `${found} found before it stopped`]
      : done?.tools === 0
        ? ["Nothing checked", "text-yellow", "No check ran"]
        : fix
          ? ["Action needed", "text-red", `${subjects(fix)} to fix first${check ? `, ${check} to confirm in the code` : ""}`]
          : partial
            ? ["Partial", "text-yellow", check ? `${subjects(check)} to confirm in the code` : "Not every check ran"]
            : check
              ? ["To confirm", "text-yellow", `${subjects(check)} to confirm in the code`]
              : last
                ? ["Low priority", "text-dim", `${subjects(last)}, unlikely to matter`]
                : ["Nothing found", "text-dim", "No findings in what was checked"];
  const tiles = report
    ? [
        { n: fix, label: "Fix first", color: "text-red" },
        { n: check, label: "Confirm", color: "text-yellow" },
        { n: last, label: "Look last", color: "text-dim" },
      ]
    : [{ n: found, label: "Found", color: found ? "text-red" : "text-dim" }];
  const bar = [...Array(fix).fill("bg-red"), ...Array(check).fill("bg-yellow"), ...Array(last).fill("bg-line"), ...(running ? ["animate-pulse bg-accent"] : [])];

  return (
    <div className="flex flex-wrap gap-4 px-6 pt-5">
      <div className="min-w-80 flex-1 rounded-xl border border-line bg-panel px-5 py-4">
        <span className={`text-[11px] font-bold tracking-widest uppercase ${color}`}>{tag}</span>
        <h2 className="mt-1 text-xl font-bold text-white">{headline}</h2>
        <p className="mt-1.5 text-[13px] leading-relaxed text-dim">
          {report?.topics.length ? `${found} finding${found > 1 ? "s" : ""} in ${subjects(report.topics.length)}. Start with: ${report.topics[0]!.title}. ` : report && done?.tools !== 0 ? `${report.summary} ` : ""}
          {partial && (
            <span className="text-yellow">
              Only {done.tools} of {SCANNERS.length} checks ran{left.length ? `: ${left.join(", ")}` : ""}.{" "}
            </span>
          )}
          <span className="text-yellow">A work system needs the company&apos;s written authorization. &quot;No findings&quot; is not the same as safe.</span>
        </p>
        <div aria-hidden className="mt-3.5 flex h-2 gap-0.5">
          {bar.map((c, i) => (
            <i key={i} className={`flex-1 rounded-sm ${c}`} />
          ))}
        </div>
      </div>
      {tiles.map((t) => (
        <div key={t.label} className="flex w-32 flex-col justify-center rounded-xl border border-line bg-panel px-4 py-3">
          <span className={`text-4xl font-bold ${t.color}`}>{t.n}</span>
          <span className={LABEL}>{t.label}</span>
        </div>
      ))}
    </div>
  );
}

const H = `mt-5 mb-2 ${LABEL}`;
const BOX = "rounded-lg border border-line bg-bg px-3.5 py-2.5 font-mono text-xs leading-relaxed break-words whitespace-pre-wrap";
const NOTE = "rounded-lg border border-l-[3px] border-line bg-bg px-3.5 py-2.5 text-[13px] text-white";
const LINK = "break-all text-blue hover:underline";
/** How each priority looks: the mark of its row and the name on its detail. A raw finding has none yet. */
const LOOK: Record<Priority, { mark: string; tint: string; name: string; text: string }> = {
  fix: { mark: "!", tint: "bg-red/15 text-red", name: "Fix first", text: "text-red" },
  check: { mark: "?", tint: "bg-yellow/15 text-yellow", name: "Confirm", text: "text-yellow" },
  last: { mark: "·", tint: "bg-line text-dim", name: "Look last", text: "text-dim" },
};

function Row({ priority, severity, title, note, on, onPick }: { priority?: Priority; severity: Finding["severity"]; title: string; note: string; on?: boolean; onPick?: () => void }) {
  const look = LOOK[priority ?? "last"];
  const chosen = priority === "fix" ? "border-red bg-red/10" : "border-accent bg-selected";
  return (
    <button
      onClick={onPick}
      disabled={!onPick}
      aria-pressed={onPick ? !!on : undefined}
      className={`flex w-full items-center gap-3.5 rounded-lg border px-4 py-3 text-left ${on ? chosen : "border-line bg-panel"} ${onPick && !on ? "hover:bg-selected" : ""}`}
    >
      <span aria-hidden className={`flex size-8 shrink-0 items-center justify-center rounded-lg font-bold ${look.tint}`}>
        {look.mark}
      </span>
      <span className="min-w-0 flex-1">
        <span className={`block ${on ? "font-bold text-white" : ""}`}>{title}</span>
        <span className="mt-0.5 block text-xs leading-relaxed text-dim">{note}</span>
      </span>
      <span className={`${PILL} ${SEV_COLOR[severity]}`}>{SEV_LABEL[severity]}</span>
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
  const deps = topic.findings.some((f) => f.pkg);
  const rules = [...new Set(topic.findings.flatMap((f) => [f.rule, ...f.refs]))];
  const links = [...new Set(topic.findings.flatMap((f) => (f.pkg ? [] : (f.links ?? []))))];
  const messages = deps ? [] : [...new Set(topic.findings.flatMap((f) => (f.message ? [f.message] : [])))];
  const scanners = SCANNERS.filter((s) => topic.findings.some((f) => f.scanner === s.id));
  const look = LOOK[topic.priority];
  return (
    <aside aria-label="Finding" className="flex w-[41rem] max-w-[48%] shrink-0 flex-col overflow-auto rounded-xl border border-line bg-panel px-6 pt-5 text-sm leading-relaxed">
      <div className="flex flex-wrap items-center gap-2">
        <span className={`${PILL} font-bold uppercase ${look.text}`}>{look.name}</span>
        <span className={`${PILL} ${SEV_COLOR[topic.severity]}`}>{SEV_LABEL[topic.severity]}</span>
        {scanners.map((s) => (
          <span key={s.id} className={`${PILL} text-dim`}>
            {s.label}
          </span>
        ))}
      </div>
      <h2 className="mt-3.5 text-lg font-bold text-white">{topic.title}</h2>
      <p className="mt-1 text-dim">{topic.because}</p>

      <h3 className={H}>What it is</h3>
      <p className="text-dim">{topic.what}</p>

      <h3 className={H}>What to do</h3>
      <p className={`${NOTE} border-l-green`}>{topic.fix}</p>

      <h3 className={H}>Is it real here?</h3>
      <p className={`${NOTE} border-l-yellow`}>{topic.confirm}</p>

      <h3 className={H}>
        {deps ? "Published flaws" : "Where"} · {topic.findings.length}
      </h3>
      <ul className="flex flex-col gap-2">
        {topic.findings.map((f, i) => (
          <li key={i} className="rounded-lg border border-line bg-bg p-3">
            {f.pkg ? <Advisory finding={f} /> : <Place finding={f} />}
          </li>
        ))}
      </ul>

      <h3 className={H}>How it was found · run it yourself</h3>
      <div className={`flex items-start gap-2 ${BOX}`}>
        <div className="min-w-0 flex-1">{command || "—"}</div>
        {command && <CopyButton text={command} label="Copy the command" />}
      </div>
      <details className="mt-2">
        <summary className="cursor-pointer text-xs text-dim">Rules, links and the tool&apos;s words</summary>
        {messages.map((m) => (
          <div key={m}>
            <p className="mt-3 mb-1 text-xs text-dim">In the tool&apos;s words:</p>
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

      {/* Stays in sight: a subject with many places makes this panel scroll. */}
      <div className="sticky bottom-0 mt-3 flex flex-wrap items-center gap-3 bg-panel py-4">
        <button
          onClick={() => {
            sessionStorage.setItem(DRAFT, question(topic, dir));
            push("/");
          }}
          className={MAIN}
        >
          Review it in the chat
        </button>
        <span className="text-xs text-dim">Writes the question; you send it.</span>
      </div>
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
          <p className="mt-2 text-xs text-dim">When it applies, in the advisory&apos;s words:</p>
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
        <pre className="mt-2 rounded bg-panel py-2 font-mono text-xs leading-relaxed">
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
