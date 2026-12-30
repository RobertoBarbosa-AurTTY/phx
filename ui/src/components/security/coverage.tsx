import { type ReactNode, useState } from "react";
import type { AttackFinding, Cover, Coverage, Exchange, Route } from "@/lib/attack";
import { routeOf, telling } from "@/lib/security-map";
import { BTN, MAIN } from "./mapa";

/** The columns, and which probes each one stands for — the same split as the engine (crates/security/src/attack.rs). */
const GROUP: Record<string, string[]> = {
  SQL: ["sqli-error", "sqli-blind"],
  XSS: ["reflected-xss", "stored-xss"],
  Template: ["ssti"],
  SSRF: ["ssrf"],
  Access: ["broken-access"],
  CSRF: ["csrf"],
  Redirect: ["open-redirect"],
  Upload: ["file-upload"],
};
const probeOf = (f: AttackFinding) => f.probe;
const routeKey = (method: string, path: string) => `${method.toUpperCase()} ${path.split("?")[0]}`;
const label = (r: Route) => `${r.method} ${r.path}${r.params[0] && !r.path.includes("?") && !r.path.includes("{") ? `?${r.params[0]}=` : ""}`;

const COVER: Record<Cover, { cell: string; mark: ReactNode; word: string }> = {
  "got-in": { cell: "border-red/50 bg-[color-mix(in_srgb,var(--color-red)_22%,var(--color-bg))] text-red", mark: "✕", word: "Got in" },
  blocked: { cell: "border-green/30 bg-[color-mix(in_srgb,var(--color-green)_12%,var(--color-bg))] text-green", mark: "✓", word: "Blocked" },
  unclear: { cell: "border-yellow/30 bg-[color-mix(in_srgb,var(--color-yellow)_12%,var(--color-bg))] text-yellow", mark: "?", word: "Unclear" },
  untested: { cell: "coverage-hatch border-line text-dim", mark: "", word: "Not tested" },
  na: { cell: "border-transparent text-dim/40", mark: "·", word: "Does not apply" },
};

interface Sel {
  r: number;
  c: number;
}

/** The grid of every route against every parameter attack, and what it would open next. */
export function CoverageView({ coverage, findings, accounts, running, onRepeat, onFix }: { coverage?: Coverage; findings: AttackFinding[]; accounts: number; running: boolean; onRepeat: (ex: Exchange) => void; onFix: (f: AttackFinding) => void }) {
  const [sel, setSel] = useState<Sel>();
  if (!coverage || !coverage.routes.length)
    return (
      <div className="flex min-h-0 flex-1">
        <p className="m-auto max-w-md px-6 text-center text-sm text-dim">{running ? "Mapping the routes…" : "Run audit + attack to see every route against every attack. A route the spider did not reach is not on the grid."}</p>
      </div>
    );

  const findingAt = (r: number, c: number) => {
    const key = routeKey(coverage.routes[r]!.method, coverage.routes[r]!.path);
    const ids = GROUP[coverage.columns[c]!] ?? [];
    return findings.find((f) => f.verdict === "vulnerable" && ids.includes(probeOf(f)) && f.proof.some((ex) => routeKey(ex.method, ex.path) === key));
  };

  return (
    <div className="flex min-h-0 flex-1">
      <div className="min-w-0 flex-1 overflow-auto p-6">
       <div className="flex min-h-full w-fit flex-col">
        <table className="border-separate border-spacing-1 text-sm">
          <thead>
            <tr>
              <th className="px-2 pb-2 text-left font-normal text-dim">Route</th>
              {coverage.columns.map((c) => (
                <th key={c} className="px-2 pb-2 text-center font-normal text-dim">
                  {c}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {coverage.routes.map((r, ri) => (
              <tr key={`${r.method} ${r.path}`}>
                <td className="py-1 pr-4 font-mono whitespace-nowrap text-text">{label(r)}</td>
                {coverage.cells[ri]!.map((cover, ci) => {
                  const look = COVER[cover];
                  const can = cover !== "na";
                  const on = sel?.r === ri && sel.c === ci;
                  return (
                    <td key={ci} className="p-0">
                      {can ? (
                        <button
                          onClick={() => setSel({ r: ri, c: ci })}
                          aria-pressed={on}
                          title={`${coverage.columns[ci]} · ${look.word}`}
                          className={`grid h-9 w-full min-w-[4.5rem] place-items-center rounded border text-sm ${look.cell} ${on ? "ring-2 ring-accent" : "hover:brightness-125"}`}
                        >
                          {look.mark}
                        </button>
                      ) : (
                        <span className="grid h-9 w-full min-w-[4.5rem] place-items-center text-dim/40">·</span>
                      )}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
        <div className="mt-auto"><Legend /></div>
       </div>
      </div>
      <aside aria-label="Coverage" className="w-[26rem] max-w-[42%] shrink-0 overflow-y-auto border-l border-line bg-panel px-6 py-6 text-sm leading-relaxed">
        <Summary coverage={coverage} running={running} />
        <Opens coverage={coverage} accounts={accounts} />
        {sel && <Cell coverage={coverage} sel={sel} finding={findingAt(sel.r, sel.c)} onRepeat={onRepeat} onFix={onFix} />}
      </aside>
    </div>
  );
}

function Legend() {
  const items: [Cover, string][] = [["got-in", "got in"], ["blocked", "blocked"], ["unclear", "unclear"], ["untested", "not tested"], ["na", "does not apply"]];
  return (
    <div className="mt-6 flex flex-wrap gap-x-5 gap-y-2 text-xs text-dim">
      {items.map(([k, text]) => (
        <span key={k} className="flex items-center gap-1.5">
          <span className={`grid size-5 place-items-center rounded border text-[11px] ${COVER[k].cell}`}>{COVER[k].mark}</span>
          {text}
        </span>
      ))}
    </div>
  );
}

const countAll = (coverage: Coverage, keep: (c: Cover) => boolean) => coverage.cells.reduce((n, row) => n + row.filter(keep).length, 0);

function Summary({ coverage, running }: { coverage: Coverage; running: boolean }) {
  const total = countAll(coverage, (c) => c !== "na");
  const done = countAll(coverage, (c) => c === "got-in" || c === "blocked" || c === "unclear");
  const gotIn = countAll(coverage, (c) => c === "got-in");
  const pct = total ? Math.round((done / total) * 100) : 0;
  return (
    <div>
      <h2 className="text-lg font-bold text-white">
        {done} of {total} tests done
      </h2>
      <div className="mt-3 h-2 overflow-hidden rounded-full bg-line">
        <div className="h-full rounded-full bg-accent" style={{ width: `${pct}%` }} />
      </div>
      <p className="mt-2 text-dim">
        {pct}% tried, <span className={gotIn ? "text-red" : "text-green"}>{gotIn} got in</span>. {running ? "Still testing." : "The rest is unknown, not safe."}
      </p>
    </div>
  );
}

/** Honest next steps, read from the grid: what plainly unlocks more cells. */
function Opens({ coverage, accounts }: { coverage: Coverage; accounts: number }) {
  const access = coverage.columns.indexOf("Access");
  const accessUntested = access < 0 ? 0 : coverage.cells.filter((row) => row[access] === "untested").length;
  const untested = countAll(coverage, (c) => c === "untested");
  const opens: { title: string; sub: string }[] = [];
  if (accessUntested > 0 && accounts < 2) opens.push({ title: "Add two test accounts", sub: `Opens the access tests on ${accessUntested} route${accessUntested > 1 ? "s" : ""}` });
  if (untested > 0) opens.push({ title: "Point phx at a page that links the rest", sub: "The spider tests only what it can reach from the address" });
  if (!opens.length) return null;
  return (
    <div className="mt-6">
      <h3 className="mb-2 text-[13px] font-semibold text-dim">What opens more tests</h3>
      <ul className="space-y-2">
        {opens.map((o) => (
          <li key={o.title} className="rounded-lg border border-line bg-bg px-3 py-2">
            <p className="font-semibold text-white">{o.title}</p>
            <p className="text-xs text-dim">{o.sub}</p>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Cell({ coverage, sel, finding, onRepeat, onFix }: { coverage: Coverage; sel: Sel; finding?: AttackFinding; onRepeat: (ex: Exchange) => void; onFix: (f: AttackFinding) => void }) {
  const cover = coverage.cells[sel.r]![sel.c]!;
  const look = COVER[cover];
  const route = coverage.routes[sel.r]!;
  const proof = finding?.proof[0];
  return (
    <div className="mt-6 border-t border-line pt-5">
      <h3 className="font-bold text-white">
        {coverage.columns[sel.c]} on <span className="font-mono text-text">{label(route)}</span>
      </h3>
      <p className={`mt-1 ${cover === "got-in" ? "text-red" : cover === "blocked" ? "text-green" : cover === "unclear" ? "text-yellow" : "text-dim"}`}>● {look.word}</p>
      {finding && proof ? (
        <>
          <p className="mt-2 text-dim">{finding.reading}</p>
          <div className="mt-3 overflow-hidden rounded-lg bg-bg py-2 font-mono text-xs">
            <p className="px-3 break-all text-dim">
              {proof.method} {routeOf(proof.path)}
            </p>
            <p className="mt-1 bg-red/20 px-3 py-0.5 break-all text-white">
              {proof.status} {telling(proof)}
            </p>
          </div>
          <div className="mt-4 flex flex-wrap gap-2">
            <button onClick={() => onRepeat(proof)} className={BTN}>
              Repeat by hand
            </button>
            <button onClick={() => onFix(finding)} className={MAIN}>
              Fix it in the chat
            </button>
          </div>
        </>
      ) : (
        <p className="mt-2 text-dim">
          {cover === "blocked" && "The attack was sent here and did not get through — this time. Not a guarantee."}
          {cover === "unclear" && "The attack was sent, but the answer did not settle it. Worth a look by hand."}
          {cover === "untested" && "This attack was never sent to this route. Not tested is not safe."}
        </p>
      )}
    </div>
  );
}
