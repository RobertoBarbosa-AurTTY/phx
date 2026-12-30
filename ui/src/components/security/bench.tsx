import { useEffect, useMemo, useState } from "react";
import * as api from "@/lib/api";
import type { Exchange } from "@/lib/attack";
import { modeOf } from "@/lib/attack";
import { CopyButton } from "../chat/markdown";

/** What a finding leaves for the bench to pick up, in sessionStorage: the target and a request to start from. */
export const BENCH = "phx.bench";
export interface BenchSeed {
  base: string;
  request: string;
}

/** The last attack's findings, left for the bench's side column so a result can be reopened and poked by hand. */
export const ATTACK = "phx.bench.attack";
export interface AttackSeed {
  title: string;
  verdict: string;
  method: string;
  path: string;
  request: string;
  base: string;
}

const MAIN = "h-10 rounded-lg bg-accent px-5 font-bold whitespace-nowrap text-bg disabled:opacity-40";
const BTN = "flex h-10 items-center gap-2 rounded-lg border border-line px-3 text-[13px] whitespace-nowrap hover:bg-selected disabled:opacity-40";
const INPUT = "rounded border border-line bg-bg px-2 py-1.5 font-mono text-xs outline-none placeholder:text-dim focus:border-accent";
const LABEL = "text-[11px] font-bold tracking-widest text-dim uppercase";

const DEFAULT_REQUEST = "GET /api/orders/1 HTTP/1.1\nHost: 127.0.0.1:3000\nAccept: application/json";
type Identity = { name: string; header: string };

const shellQuote = (s: string) => `'${s.replaceAll("'", "'\\''")}'`;
const is2xx = (ex?: Exchange) => !!ex && !ex.error && ex.status >= 200 && ex.status < 300;

/** The typed request as a curl command against the base, so the exact call can be run in a terminal too. */
export function asCurl(base: string, request: string): string {
  const [head = "", ...rest] = request.replace(/\r\n/g, "\n").split("\n");
  const [method = "GET", path = "/"] = head.trim().split(/\s+/);
  const blank = rest.indexOf("");
  const headerLines = blank === -1 ? rest : rest.slice(0, blank);
  const body = blank === -1 ? "" : rest.slice(blank + 1).join("\n");
  const parts = ["curl", "-sS"];
  if (method !== "GET") parts.push("-X", method);
  for (const line of headerLines) if (line.includes(":") && !/^host:/i.test(line)) parts.push(`-H ${shellQuote(line.trim())}`);
  if (body) parts.push(`--data ${shellQuote(body)}`);
  parts.push(shellQuote(base.replace(/\/$/, "") + path));
  return parts.join(" ");
}

/** The method and path of the first line of a raw request, for labels and the generated test. */
export function methodPath(request: string): { method: string; path: string } {
  const first = request.replace(/\r\n/g, "\n").split("\n")[0] ?? "";
  const [method = "GET", path = "/"] = first.trim().split(/\s+/);
  return { method, path };
}

/**
 * The last number in the request's first line (an object id, e.g. /orders/1042). It is what the sweep walks
 * over: give it a new id and get the same request pointed at a neighbour. Returns nothing when there is no id.
 */
export function pathNumber(request: string): { n: number; make: (id: number) => string } | undefined {
  const lines = request.replace(/\r\n/g, "\n").split("\n");
  const seg = (lines[0] ?? "").split(" ");
  const path = seg[1];
  if (!path) return undefined;
  const m = path.match(/\d+(?=\D*$)/); // the last run of digits in the path (not in the HTTP version)
  if (!m || m.index === undefined) return undefined;
  const at = m.index;
  const len = m[0].length;
  return {
    n: Number(m[0]),
    make: (id) => [[seg[0], path.slice(0, at) + id + path.slice(at + len), ...seg.slice(2)].join(" "), ...lines.slice(1)].join("\n"),
  };
}

/** The id and a few of its neighbours, never below zero, for the sweep's columns. */
export function neighbours(n: number): number[] {
  return [...new Set([n - 1, n, n + 1, n + 2].filter((x) => x >= 0))];
}

/** The answer lines, each marked when it does not also appear in the baseline — "what changed from a normal access". */
export function diffLines(base: string, now: string): { text: string; added: boolean }[] {
  const left = new Map<string, number>();
  for (const l of base.replace(/\r\n/g, "\n").split("\n")) left.set(l, (left.get(l) ?? 0) + 1);
  return now.replace(/\r\n/g, "\n").split("\n").map((text) => {
    const n = left.get(text) ?? 0;
    if (n > 0) {
      left.set(text, n - 1);
      return { text, added: false };
    }
    return { text, added: true };
  });
}

/**
 * The one-line verdict comparing the chosen account's answer to a baseline (a "normal access"). The clear tell
 * is a 2xx where the baseline is blocked (401/403): the account reached something an outsider cannot.
 */
export function verdictOf(whoChosen: string, chosen: Exchange, whoBase: string, base?: Exchange): string | undefined {
  if (chosen.error || !is2xx(chosen) || !base || base.error) return undefined;
  if (base.status === 401 || base.status === 403) return `GOT IN — ${whoChosen} gets ${chosen.status} where ${whoBase} is blocked (${base.status}).`;
  if (is2xx(base) && base.resBody !== chosen.resBody) return `${whoChosen} and ${whoBase} both get in, but the data differs — check whose it is.`;
  return undefined;
}

/** The account's header with its secret replaced by a placeholder, so a generated test never carries a real token. */
function maskedHeader(header: string, who: string): string {
  const i = header.indexOf(":");
  if (i === -1) return "";
  const key = header.slice(0, i).trim();
  const parts = header.slice(i + 1).trim().split(/\s+/);
  const scheme = /^(Bearer|Basic|Token)$/i.test(parts[0] ?? "") ? `${parts[0]} ` : "";
  return `${key}: ${scheme}<${who} session>`;
}

/**
 * A portable regression test from the current request: as this account, the call must NOT come back 2xx. It
 * fails while the hole is open and passes once access control is fixed. The token is a placeholder, never real.
 */
export function testScript(url: string, request: string, whoName: string, header: string): string {
  const { method, path } = methodPath(request);
  const who = whoName.trim() || "the account";
  const target = url.replace(/\/$/, "") + path;
  const hdr = maskedHeader(header, who);
  const flags = [method !== "GET" ? `-X ${method}` : "", hdr ? `-H ${shellQuote(hdr)}` : ""].filter(Boolean).join(" ");
  return [
    "#!/usr/bin/env bash",
    `# IDOR regression: as ${who}, ${method} ${path} must NOT return 2xx.`,
    "# Fails today (the hole is open) and passes once access control is fixed.",
    "set -euo pipefail",
    `code=$(curl -sS -o /dev/null -w '%{http_code}' ${flags} ${shellQuote(target)})`,
    'if [ "$code" -ge 200 ] && [ "$code" -lt 300 ]; then',
    `  echo "IDOR still open: ${who} read it ($code)"; exit 1`,
    "fi",
    'echo "ok: denied ($code)"',
  ].join("\n");
}

type Result = { ex: Exchange; base?: Exchange; whoChosen: string; whoBase: string; header: string };
type Row = { as: number | null; cells: (Exchange | undefined)[] };
type Grid = { cols: { id: number | null; request: string }[]; rows: Row[] };

/**
 * The workbench of the security tab: take one request phx already made (or type your own), change it, send it
 * again as any logged-in account, and read the exact answer against a normal access. The scope lock is the
 * attacker's — loopback is your own copy; any other host needs the owner's written authorization — and the
 * account's session header is masked in what comes back. The account sweep walks the same request over every
 * account and a few neighbouring ids at once, which is how an access-control hole (one customer reading
 * another's data) shows itself.
 */
export function BenchView({ url }: { url: string }) {
  const [request, setRequest] = useState(DEFAULT_REQUEST);
  const [identities, setIdentities] = useState<Identity[]>([]);
  const [sendAs, setSendAs] = useState<number | null>(null);
  const [baseAs, setBaseAs] = useState<number | null>(null);
  const [result, setResult] = useState<Result>();
  const [grid, setGrid] = useState<Grid>();
  const [attack, setAttack] = useState<AttackSeed[]>([]);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const mode = modeOf(url);
  const ready = identities.filter((i) => i.name.trim() && i.header.includes(":"));
  const whoLabel = (as: number | null) => (as === null ? "nobody" : identities[as]?.name.trim() || `account ${as + 1}`);

  // A finding may hand the bench a request to start from; the last attack leaves its findings for the side column.
  useEffect(() => {
    const raw = sessionStorage.getItem(BENCH);
    if (raw) {
      sessionStorage.removeItem(BENCH);
      try {
        const seed = JSON.parse(raw) as BenchSeed;
        if (seed.request) setRequest(seed.request);
      } catch {
        /* a malformed seed is ignored; the defaults stand */
      }
    }
    try {
      const list = JSON.parse(sessionStorage.getItem(ATTACK) ?? "[]") as AttackSeed[];
      if (Array.isArray(list)) setAttack(list);
    } catch {
      /* no attack history is fine */
    }
  }, []);

  async function send(as: number | null, req: string): Promise<Exchange | undefined> {
    if (mode !== "local") return undefined;
    const identity = as === null ? null : ready.indexOf(identities[as]!);
    try {
      return await api.repeat({ base: url, authorized: true, request: req, sendAs: identity, identities: ready });
    } catch (e) {
      setProblem(api.messageOf(e));
      return undefined;
    }
  }

  async function runOne() {
    setBusy(true);
    setProblem(undefined);
    setGrid(undefined);
    const ex = await send(sendAs, request);
    if (ex) {
      const base = baseAs !== sendAs ? await send(baseAs, request) : undefined;
      setResult({ ex, base, whoChosen: whoLabel(sendAs), whoBase: whoLabel(baseAs), header: sendAs === null ? "" : identities[sendAs]?.header ?? "" });
    }
    setBusy(false);
  }

  async function runSweep() {
    setBusy(true);
    setProblem(undefined);
    const pn = pathNumber(request);
    const cols = pn ? neighbours(pn.n).map((id) => ({ id, request: pn.make(id) })) : [{ id: null, request }];
    const who: (number | null)[] = [null, ...ready.map((i) => identities.indexOf(i))];
    const rows: Row[] = [];
    for (const as of who) {
      const cells: (Exchange | undefined)[] = [];
      for (const c of cols) cells.push(await send(as, c.request));
      rows.push({ as, cells });
    }
    setGrid({ cols, rows });
    const first = rows.find((r) => r.cells[0])?.cells[0];
    if (first) setResult({ ex: first, whoChosen: whoLabel(rows[0]!.as), whoBase: whoLabel(baseAs), header: "" });
    setBusy(false);
  }

  const sendDisabled = busy || mode !== "local";

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* Accounts to send as */}
      <div className="flex flex-wrap items-center gap-2 border-b border-line bg-panel px-6 py-2.5 text-xs">
        <span className={LABEL}>Send as</span>
        <div className="flex flex-wrap gap-1">
          <button onClick={() => setSendAs(null)} aria-pressed={sendAs === null} className={`rounded-full border px-3 py-1 ${sendAs === null ? "border-accent bg-selected text-white" : "border-line text-dim hover:text-text"}`}>nobody</button>
          {identities.map((id, i) => (
            <button key={i} onClick={() => setSendAs(i)} aria-pressed={sendAs === i} disabled={!id.header.includes(":")} className={`rounded-full border px-3 py-1 disabled:opacity-40 ${sendAs === i ? "border-accent bg-selected text-white" : "border-line text-dim hover:text-text"}`}>{id.name.trim() || `account ${i + 1}`}</button>
          ))}
        </div>
        <div className="flex flex-1 flex-wrap items-center justify-end gap-1.5">
          {identities.map((id, i) => (
            <div key={i} className="flex items-center gap-1">
              <input value={id.name} onChange={(e) => setIdentities((xs) => xs.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))} placeholder={`account ${i + 1}`} className={`${INPUT} w-24`} />
              <input value={id.header} onChange={(e) => setIdentities((xs) => xs.map((x, j) => (j === i ? { ...x, header: e.target.value } : x)))} spellCheck={false} placeholder="Cookie: session=…  or  Authorization: Bearer …" className={`${INPUT} w-72`} />
              <button onClick={() => { setIdentities((xs) => xs.filter((_, j) => j !== i)); if (sendAs === i) setSendAs(null); if (baseAs === i) setBaseAs(null); }} className="px-1.5 text-dim hover:text-red" title="remove">✕</button>
            </div>
          ))}
          <button onClick={() => setIdentities((xs) => [...xs, { name: "", header: "" }])} className="text-accent hover:underline">+ account</button>
        </div>
      </div>

      {problem && <p role="alert" className="mx-6 mt-4 rounded-lg border border-yellow/30 bg-yellow/5 p-3 text-sm text-yellow">{problem}</p>}

      <div className="flex min-h-0 flex-1 flex-col">
        <div className="flex min-h-0 flex-1 gap-4 px-6 py-5">
          {/* From the last attack */}
          {(attack.length > 0 || ready.length > 0) && (
            <aside className="flex w-52 shrink-0 flex-col gap-4 overflow-auto">
              {attack.length > 0 && (
                <div>
                  <h3 className={`mb-2 ${LABEL}`}>From the last attack</h3>
                  <ul className="flex flex-col gap-1">
                    {attack.map((s, i) => (
                      <li key={i}>
                        <button onClick={() => { setRequest(s.request); setResult(undefined); setGrid(undefined); }} className="w-full rounded-lg border border-line px-3 py-2 text-left hover:bg-selected">
                          <span className="flex items-center gap-1.5 text-[13px]"><span aria-hidden className={s.verdict === "vulnerable" ? "text-red" : s.verdict === "blocked" ? "text-green" : "text-yellow"}>●</span>{s.title}</span>
                          <span className="mt-0.5 block truncate font-mono text-[11px] text-dim">{s.method} {s.path}</span>
                        </button>
                      </li>
                    ))}
                  </ul>
                </div>
              )}
              {ready.length > 0 && (
                <div>
                  <h3 className={`mb-2 ${LABEL}`}>Accounts</h3>
                  <ul className="flex flex-col gap-0.5 font-mono text-[11px] text-dim">
                    {ready.map((id, i) => (
                      <li key={i}>{`{{${id.name.trim()}}}`}</li>
                    ))}
                  </ul>
                </div>
              )}
            </aside>
          )}

          {/* Request */}
          <section className="flex min-w-0 flex-1 flex-col">
            <header className="mb-2 flex items-center gap-2">
              <span className={LABEL}>Request</span>
              <span className="text-xs text-dim">as {whoLabel(sendAs)}</span>
              <span className="flex-1" />
              <CopyButton text={asCurl(url, request)} label="Copy as curl" />
              <button onClick={runSweep} disabled={sendDisabled || !ready.length} className={BTN} title={ready.length ? "" : "Add an account first"}>Sweep accounts</button>
              <button onClick={runOne} disabled={sendDisabled} className={MAIN}>{busy ? "Sending…" : "Send ⏎"}</button>
            </header>
            <textarea
              value={request}
              onChange={(e) => setRequest(e.target.value)}
              onKeyDown={(e) => { if ((e.ctrlKey || e.metaKey) && e.key === "Enter") { e.preventDefault(); void runOne(); } }}
              spellCheck={false}
              aria-label="Request"
              className="min-h-0 flex-1 resize-none rounded-lg border border-line bg-panel p-3 font-mono text-[13px] leading-relaxed text-white outline-none focus:border-accent"
            />
            <p className="mt-2 text-xs text-dim">Edit it and send with ctrl+enter. The account you pick is added as a header and stays masked; it is never typed here.</p>
          </section>

          {/* Answer, compared to a normal access */}
          <section className="flex w-[42%] min-w-0 shrink-0 flex-col">
            <header className="mb-2 flex items-center gap-2">
              <span className={LABEL}>Answer</span>
              <span className="text-xs text-dim">what changed from a normal access</span>
              <span className="flex-1" />
              <label className="flex items-center gap-1 text-xs text-dim">
                vs
                <select value={baseAs === null ? "" : baseAs} onChange={(e) => setBaseAs(e.target.value === "" ? null : Number(e.target.value))} className="rounded border border-line bg-bg px-1.5 py-1 text-xs text-text outline-none focus:border-accent">
                  <option value="">nobody</option>
                  {identities.map((id, i) => (
                    <option key={i} value={i}>{id.name.trim() || `account ${i + 1}`}</option>
                  ))}
                </select>
              </label>
              {is2xx(result?.ex) && result?.whoChosen !== "nobody" && <CopyButton text={testScript(url, request, result?.whoChosen ?? "", result?.header ?? "")} label="Turn into a test" />}
            </header>
            <div className="min-h-0 flex-1 overflow-auto rounded-lg border border-line bg-panel">
              {result ? <Answer ex={result.ex} base={result.base} /> : <p className="p-4 text-sm text-dim">Send the request to see the exact answer here. Nothing is sent until you press Send.</p>}
            </div>
            {result && (() => {
              const v = verdictOf(result.whoChosen, result.ex, result.whoBase, result.base);
              return v ? <p className="mt-3 rounded-lg border border-red/40 bg-red/10 px-3.5 py-2.5 font-mono text-xs text-red"><b>GOT IN.</b> {v.replace(/^GOT IN — /, "")}</p> : null;
            })()}
          </section>
        </div>

        {grid && <SweepGrid grid={grid} whoLabel={whoLabel} onPick={(ex, as, req) => { setRequest(req); setSendAs(as); setResult({ ex, whoChosen: whoLabel(as), whoBase: whoLabel(baseAs), header: as === null ? "" : identities[as]?.header ?? "" }); }} />}
      </div>
    </div>
  );
}

function Answer({ ex, base }: { ex: Exchange; base?: Exchange }) {
  const [headers, setHeaders] = useState(false);
  if (ex.error) return <p className="p-4 text-sm text-yellow">The request did not complete: {ex.error}</p>;
  const ok2xx = is2xx(ex);
  const body = ex.resBody || "(empty body)";
  const lines = base && !base.error ? diffLines(base.resBody, body) : undefined;
  return (
    <div className="font-mono text-xs leading-relaxed">
      <div className="flex items-center gap-2 border-b border-line px-3.5 py-2.5">
        <span className={`font-bold ${ok2xx ? "text-red" : ex.status >= 400 ? "text-green" : "text-yellow"}`}>{ex.status}</span>
        <span className="text-dim">{ex.ms}ms{ex.resHeaders["content-length"] ? ` · ${ex.resHeaders["content-length"]} bytes` : ""}</span>
        <span className="flex-1" />
        <button onClick={() => setHeaders((o) => !o)} className="text-dim hover:text-text">{headers ? "hide headers" : "headers"}</button>
      </div>
      {headers && (
        <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 border-b border-line px-3.5 py-2.5 text-dim">
          {Object.entries(ex.resHeaders).map(([k, v]) => (
            <div key={k} className="contents"><dt className="text-text">{k}</dt><dd className="break-all">{v}</dd></div>
          ))}
        </dl>
      )}
      {lines ? (
        <pre className="overflow-auto px-3.5 py-2.5 break-words whitespace-pre-wrap">{lines.map((l, i) => (
          <span key={i} className={l.added ? "block bg-red/15 text-red" : "block text-dim"}>{l.text || "\u00a0"}</span>
        ))}</pre>
      ) : (
        <pre className="overflow-auto px-3.5 py-2.5 break-words whitespace-pre-wrap text-dim">{body}</pre>
      )}
    </div>
  );
}

/**
 * The same request over every account and a few neighbouring ids. A cell is flagged when it got in where it
 * should not: a 2xx with no account at all, or a 2xx for an object two or more accounts can read — which means
 * it is not scoped to one owner. Click a cell to open that exact call above.
 */
function SweepGrid({ grid, whoLabel, onPick }: { grid: Grid; whoLabel: (as: number | null) => string; onPick: (ex: Exchange, as: number | null, request: string) => void }) {
  const crossCol = useMemo(() => grid.cols.map((_, j) => grid.rows.filter((r) => r.as !== null && is2xx(r.cells[j])).length >= 2), [grid]);
  const flagged = (r: Row, j: number) => is2xx(r.cells[j]) && (r.as === null || crossCol[j]);
  return (
    <div className="border-t border-line bg-panel px-6 py-4">
      <div className="flex flex-wrap items-start gap-6">
        <table className="font-mono text-xs">
          <thead>
            <tr className="text-dim">
              <th />
              {grid.cols.map((c, j) => (
                <th key={j} className="px-2 pb-1.5 font-normal">{c.id === null ? "id" : c.id}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {grid.rows.map((r, i) => (
              <tr key={i}>
                <td className="pr-3 text-right text-dim">{whoLabel(r.as)}</td>
                {grid.cols.map((c, j) => {
                  const ex = r.cells[j];
                  const flag = flagged(r, j);
                  const ok = is2xx(ex);
                  return (
                    <td key={j} className="px-1 py-0.5">
                      <button
                        onClick={() => ex && onPick(ex, r.as, c.request)}
                        disabled={!ex}
                        className={`flex min-w-16 items-center justify-center gap-1 rounded-md border px-2.5 py-1.5 disabled:opacity-40 ${flag ? "border-red/50 bg-red/10 text-red" : ok ? "border-line text-red" : ex && ex.status >= 400 ? "border-line text-green" : "border-line text-yellow"}`}
                      >
                        {ex?.error ? "—" : ex?.status}
                        {flag && <span aria-hidden>✕</span>}
                      </button>
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
        <div className="max-w-sm text-xs">
          <p className="font-bold text-white">Sweep</p>
          <p className="mt-1 text-dim">The same request with every account and neighbouring ids. Marked with ✕: a read with no account, or an object two or more accounts can reach — so it is not scoped to one owner. Click a cell to open it above.</p>
        </div>
      </div>
    </div>
  );
}
