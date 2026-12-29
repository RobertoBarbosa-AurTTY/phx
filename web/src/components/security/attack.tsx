"use client";

import { useMemo, useState } from "react";
import { type AttackEvent, type AttackFinding, type Exchange, IMPACT_LABEL, VERDICT_COLOR, VERDICT_LABEL, VERDICT_ORDER, modeOf } from "@/lib/attack";
import { SEVERITY_ORDER, SEV_COLOR, SEV_LABEL } from "@/lib/audit";

const MAIN = "rounded bg-accent px-4 py-2 text-center font-bold text-bg disabled:opacity-40";
const FIELD = "w-full rounded border border-line bg-panel px-3 py-2 font-mono text-sm outline-none placeholder:text-dim focus:border-accent";
const H = "mt-5 mb-1.5 text-[11px] tracking-widest text-dim uppercase";
const BOX = "rounded border border-line bg-bg px-3 py-2 font-mono text-xs leading-relaxed break-words whitespace-pre-wrap";

const key = (f: AttackFinding) => `${f.probe}:${f.title}`;

/**
 * The Attack mode of the security tab: point it at a RUNNING target and watch the attacker try to break
 * in. Loopback is your own copy (every attack); any other host is a real target and needs the owner's
 * written authorization. Each result keeps the exact request and response as proof. "blocked" ≠ safe.
 */
export function AttackView() {
  const [url, setUrl] = useState(typeof window !== "undefined" ? window.location.origin : "http://127.0.0.1:3000");
  const [authorized, setAuthorized] = useState(false);
  const [destructive, setDestructive] = useState(false);
  const [identities, setIdentities] = useState<{ name: string; header: string }[]>([]);
  const [events, setEvents] = useState<AttackEvent[]>([]);
  const [running, setRunning] = useState(false);
  const [picked, setPicked] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const mode = modeOf(url);

  const findings = useMemo(() => {
    const list = events.flatMap((e) => (e.t === "finding" ? [e.finding] : []));
    return [...list].sort((a, b) => VERDICT_ORDER.indexOf(a.verdict) - VERDICT_ORDER.indexOf(b.verdict) || SEVERITY_ORDER.indexOf(a.severity) - SEVERITY_ORDER.indexOf(b.severity));
  }, [events]);
  const held = events.flatMap((e) => (e.t === "held" ? [e] : []));
  const probes = events.flatMap((e) => (e.t === "probe" ? [e] : []));
  const surface = events.find((e) => e.t === "surface");
  const done = events.find((e) => e.t === "done");
  const chosen = findings.find((f) => key(f) === picked);

  async function run() {
    setEvents([]);
    setPicked(undefined);
    setProblem(undefined);
    setRunning(true);
    try {
      const sessions = identities.filter((i) => i.header.includes(":"));
      const res = await fetch("/api/security/attack", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ url, authorized, destructive, identities: sessions }) });
      if (!res.ok || !res.body) {
        setProblem((await res.json().catch(() => ({ error: "Could not start the attack." }))).error ?? "Could not start the attack.");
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
        const parsed = lines.filter(Boolean).map((l) => JSON.parse(l) as AttackEvent);
        for (const e of parsed) {
          if (e.t === "done") ended = true;
          if (e.t === "finding" && e.finding.verdict === "vulnerable" && !picked) setPicked(key(e.finding));
        }
        if (parsed.length) setEvents((prev) => [...prev, ...parsed]);
      }
      if (!ended) setProblem("The attack stopped before the end: what is below is incomplete.");
    } catch {
      setProblem("The attack was cut before the end: what is below is incomplete.");
    } finally {
      setRunning(false);
    }
  }

  return (
    <div className="flex min-h-0 flex-1">
      {/* Target + mode */}
      <aside className="flex w-72 shrink-0 flex-col gap-3 overflow-auto border-r border-line p-4">
        <div>
          <span className="mb-1 block text-[11px] tracking-wide text-dim uppercase">Running target (URL)</span>
          <input value={url} onChange={(e) => setUrl(e.target.value)} spellCheck={false} placeholder="http://127.0.0.1:3000" className={FIELD} />
          <span className="mt-1 block text-xs text-dim">It spiders the site from here and attacks every parameter it finds. A URL with its own parameters (…/search?q=) is tested too.</span>
          {mode && (
            <span className={`mt-1.5 inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs ${mode === "local" ? "border-green/40 bg-green/10 text-green" : "border-red/40 bg-red/10 text-red"}`}>
              <span aria-hidden>●</span> {mode === "local" ? "local — your own copy" : "prod — a real target"}
            </span>
          )}
        </div>

        {mode === "prod" && (
          <div className="rounded border border-red/30 bg-red/5 p-2.5 text-xs leading-relaxed text-red/90">
            <label className="flex cursor-pointer items-start gap-2">
              <input type="checkbox" checked={authorized} onChange={(e) => setAuthorized(e.target.checked)} className="mt-0.5" />
              <span>I have the owner's written authorization to test this host.</span>
            </label>
            <label className={`mt-2 flex items-start gap-2 ${authorized ? "cursor-pointer" : "cursor-not-allowed opacity-40"}`}>
              <input type="checkbox" checked={destructive} disabled={!authorized} onChange={(e) => setDestructive(e.target.checked)} className="mt-0.5" />
              <span>Allow attacks that write or run code (destructive).</span>
            </label>
          </div>
        )}

        <div>
          <span className="mb-1 block text-[11px] tracking-wide text-dim uppercase">Sessions — for access tests (IDOR)</span>
          <div className="flex flex-col gap-1.5">
            {identities.map((id, i) => (
              <div key={i} className="flex flex-col gap-1 rounded border border-line bg-panel p-1.5">
                <div className="flex items-center gap-1">
                  <input
                    value={id.name}
                    onChange={(e) => setIdentities((xs) => xs.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))}
                    placeholder={`account ${i + 1}`}
                    className="w-20 shrink-0 rounded border border-line bg-bg px-1.5 py-1 font-mono text-xs outline-none focus:border-accent"
                  />
                  <button onClick={() => setIdentities((xs) => xs.filter((_, j) => j !== i))} className="ml-auto px-1.5 text-dim hover:text-red" title="remove">
                    ✕
                  </button>
                </div>
                <input
                  value={id.header}
                  onChange={(e) => setIdentities((xs) => xs.map((x, j) => (j === i ? { ...x, header: e.target.value } : x)))}
                  spellCheck={false}
                  placeholder="Cookie: session=…  (or Authorization: Bearer …)"
                  className="w-full rounded border border-line bg-bg px-1.5 py-1 font-mono text-xs outline-none placeholder:text-dim focus:border-accent"
                />
              </div>
            ))}
          </div>
          <button onClick={() => setIdentities((xs) => [...xs, { name: "", header: "" }])} className="mt-1 text-xs text-accent hover:underline">
            + Add a session
          </button>
          <p className="mt-1 text-xs text-dim">Paste one logged-in account's session header per row. Two or more lets it check whether one account reads another's data.</p>
        </div>

        <button onClick={run} disabled={running || !mode || (mode === "prod" && !authorized)} className={MAIN}>
          {running ? "Attacking…" : "▶ Run attack"}
        </button>

        {probes.length > 0 && (
          <div className="mt-1 flex flex-col gap-1.5">
            {probes.map((p) => {
              const f = findings.find((x) => x.probe === p.id);
              return (
                <div key={p.id} title={p.about} className="flex items-center justify-between gap-2 rounded border border-line bg-panel px-2.5 py-1.5 text-sm">
                  <span className="min-w-0 truncate">{p.label}</span>
                  <span className={`shrink-0 text-xs ${f ? VERDICT_COLOR[f.verdict] : "text-accent"}`}>{f ? VERDICT_LABEL[f.verdict] : "running…"}</span>
                </div>
              );
            })}
          </div>
        )}

        <p className="mt-auto rounded border border-yellow/30 bg-yellow/5 p-2.5 text-xs leading-relaxed text-yellow">
          It sends real requests to the target. Loopback is your own copy. A real host needs the owner's written authorization. "blocked" means the attack was tried and refused — not that the target is safe.
        </p>
      </aside>

      {/* Results arriving */}
      <div className="min-w-0 flex-1 overflow-auto p-4">
        {problem && (
          <p role="alert" className="mb-3 rounded border border-yellow/30 bg-yellow/5 p-2.5 text-sm text-yellow">
            {problem}
          </p>
        )}
        {!events.length && !problem && !running && <p className="mt-10 text-center text-sm text-dim">Point at a running target and press Run attack. The attacker tries to break in and the proof shows up as it goes.</p>}

        {surface?.t === "surface" && (
          <p className="mb-3 text-xs text-dim">
            Crawled <b className="text-text">{surface.pages}</b> page(s), found <b className="text-text">{surface.endpoints}</b> endpoint(s) with parameters to attack{surface.isPhx ? " · detected a phx install" : ""}.
            {surface.endpoints === 0 && " Give a URL with parameters, or a site with links and forms, so there is a surface to test."}
          </p>
        )}

        {done?.t === "done" && (
          <p className="mb-3 text-sm">
            <b className={done.vulnerable ? "text-red" : "text-text"}>{done.vulnerable}</b> got in of {done.probes} attack(s). <span className="text-dim">"blocked" is not a clean bill of health.</span>
          </p>
        )}

        <ul className="flex flex-col gap-1.5">
          {findings.map((f) => (
            <li key={key(f)}>
              <button
                onClick={() => setPicked(key(f))}
                aria-pressed={key(f) === picked}
                className={`flex w-full items-start gap-3 rounded border px-3 py-2 text-left ${key(f) === picked ? "border-accent bg-selected" : "border-line bg-panel hover:bg-selected"}`}
              >
                <span className={`mt-0.5 w-16 shrink-0 font-mono text-[11px] font-bold ${VERDICT_COLOR[f.verdict]}`}>{VERDICT_LABEL[f.verdict]}</span>
                <span className="min-w-0">
                  <span className="block">{f.title}</span>
                  <span className="mt-0.5 block text-xs text-dim">
                    <span className={SEV_COLOR[f.severity]}>{SEV_LABEL[f.severity]}</span> · {IMPACT_LABEL[f.impact]}
                  </span>
                </span>
              </button>
            </li>
          ))}
        </ul>

        {held.length > 0 && (
          <section className="mt-6">
            <h2 className="text-sm font-bold text-dim">Held — not run here</h2>
            <ul className="mt-1.5 flex flex-col gap-1">
              {held.map((h) => (
                <li key={h.id} className="rounded border border-line/60 bg-panel/50 px-3 py-1.5 text-xs text-dim">
                  <span className="text-text/70">{h.label}</span> <span className="opacity-70">({IMPACT_LABEL[h.impact]})</span> — {h.reason}
                </li>
              ))}
            </ul>
          </section>
        )}
        {running && <p className="mt-3 animate-pulse text-sm text-accent">Attacking…</p>}
      </div>

      {chosen && <AttackDetail finding={chosen} base={events.find((e) => e.t === "target")?.t === "target" ? (events.find((e) => e.t === "target") as { base: string }).base : url} />}
    </div>
  );
}

/** One result: what the attack tries, the engine's reading (marked as interpretation), and the proof. */
function AttackDetail({ finding, base }: { finding: AttackFinding; base: string }) {
  return (
    <aside aria-label="Finding" className="w-[34rem] max-w-[46%] shrink-0 overflow-auto border-l border-line p-4 text-sm leading-relaxed">
      <div className="flex items-start gap-2">
        <span className={`mt-0.5 shrink-0 font-mono text-xs font-bold ${VERDICT_COLOR[finding.verdict]}`}>{VERDICT_LABEL[finding.verdict]}</span>
        <h2 className="font-bold text-white">{finding.title}</h2>
      </div>
      {finding.verified && <p className="mt-1 inline-block rounded-full border border-red/40 bg-red/10 px-2 py-0.5 font-mono text-[11px] text-red">✓✓ verified — re-ran and got in again</p>}
      <p className="mt-1 font-mono text-xs text-dim">
        <span className={SEV_COLOR[finding.severity]}>{SEV_LABEL[finding.severity]}</span> · {IMPACT_LABEL[finding.impact]}
        {finding.cwe.length ? ` · ${finding.cwe.join(" · ")}` : ""}
      </p>

      <h3 className={H}>What it tries</h3>
      <p>{finding.what}</p>

      <h3 className={H}>Reading · the engine's take, not fact</h3>
      <p className="rounded border-l-2 border-accent bg-panel py-2 pl-3 text-text/80">{finding.reading}</p>

      <h3 className={H}>Proof · {finding.proof.length} request(s) — replay them yourself</h3>
      <div className="flex flex-col gap-2">
        {finding.proof.map((x, i) => (
          <Proof key={i} base={base} ex={x} />
        ))}
        {!finding.proof.length && <p className="text-xs text-dim">No request was kept (the attack did not reach the target).</p>}
      </div>
    </aside>
  );
}

const shellQuote = (s: string) => `'${s.replaceAll("'", "'\\''")}'`;
function asCurl(base: string, e: Exchange): string {
  const headers = Object.entries(e.reqHeaders).map(([k, v]) => `-H ${shellQuote(`${k}: ${v}`)}`);
  const method = e.method !== "GET" ? `-X ${e.method} ` : "";
  const body = e.reqBody ? `--data ${shellQuote(e.reqBody)} ` : "";
  return `curl -sS ${method}${headers.join(" ")} ${body}${shellQuote(base + e.path)}`;
}

function Proof({ base, ex }: { base: string; ex: Exchange }) {
  const [open, setOpen] = useState(false);
  const result = ex.error ? `error: ${ex.error}` : `→ ${ex.status} · ${ex.ms}ms${ex.resHeaders["content-length"] ? ` · ${ex.resHeaders["content-length"]} bytes` : ""}`;
  return (
    <div className={BOX}>
      <div>{asCurl(base, ex)}</div>
      <button onClick={() => setOpen((o) => !o)} className={`mt-1 ${ex.error ? "text-yellow" : ex.status >= 200 && ex.status < 300 ? "text-red" : "text-green"}`}>
        {result} {ex.resBody ? (open ? "▾" : "▸") : ""}
      </button>
      {open && ex.resBody && <pre className="mt-1 max-h-48 overflow-auto border-t border-line pt-1 text-dim">{ex.resBody.slice(0, 2000)}</pre>}
    </div>
  );
}
