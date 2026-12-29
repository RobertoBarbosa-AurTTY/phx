"use client";

import type { ReactNode } from "react";
import type { Delegations, Usage, UsageLine } from "@/lib/usage";
import { EscClose } from "./esc-close";
import { compact, money } from "@/lib/format";

export type UsageState = { status: "loading" } | { status: "error"; message: string } | { status: "ready"; usage: Usage };

const percent = (v: number) => `${Math.round(v * 100)}%`;

function dayLabel(day: string): string {
  const [y, m, d] = day.split("-").map(Number) as [number, number, number];
  const weekday = new Date(y, m - 1, d).toLocaleDateString("en-US", { weekday: "short" });
  return `${weekday} ${String(d).padStart(2, "0")}/${String(m).padStart(2, "0")}`;
}

function Tile({ label, value, caption, color = "text-white" }: { label: string; value: string; caption: string; color?: string }) {
  return (
    <div className="rounded-box bg-bg px-4 py-3.5">
      <dt className="text-xs text-dim">{label}</dt>
      <dd className={`mt-1 text-3xl leading-9 font-bold tracking-tight ${color}`}>{value}</dd>
      <dd className="mt-1 text-xs text-dim">{caption}</dd>
    </div>
  );
}

function Section({ title, note, children }: { title: string; note?: string; children: ReactNode }) {
  return (
    <section className="mt-7">
      <h3 className="border-l-[3px] border-accent pl-2.5 font-bold text-white">
        {title}
        {note && <span className="ml-3 font-normal text-dim">{note}</span>}
      </h3>
      <div className="mt-3 overflow-x-auto">{children}</div>
    </section>
  );
}

const th = "pb-2 pl-4 text-right font-normal first:pl-0 first:text-left";
const td = "py-2 pl-4 text-right whitespace-nowrap first:pl-0 first:text-left";

function Backend({ line, total, reset }: { line: UsageLine; total: number; reset: string }) {
  const active = line.calls > 0 || line.tokens > 0;
  const share = total ? line.tokens / total : 0;
  const q = line.quota;
  const used = q ? q.used / q.limit : 0;
  return (
    <tr className={`border-t border-line ${active ? "" : "text-dim"}`}>
      <td className={td}>
        <span className={`flex items-center gap-2.5 ${active ? "font-bold text-white" : ""}`}>
          <span aria-hidden className={`size-2 rounded-full ${active ? "bg-green" : "border border-dim"}`} />
          {line.label}
          {q && (
            <span className="text-xs font-normal text-dim">
              <span className={used >= 0.8 ? "text-red" : used >= 0.6 ? "text-yellow" : q.used ? "text-text" : ""}>
                {q.used}/{q.limit}
              </span>{" "}
              · resets {reset}
            </span>
          )}
        </span>
      </td>
      <td className={td}>{line.calls}</td>
      <td className={td}>{compact(line.tokens)}</td>
      <td className={`${td} w-2/5`}>
        <span className="flex items-center gap-3">
          {active ? <Bar value={share} /> : <span className="flex-1" />}
          <span className="w-9">{active ? percent(share) : "–"}</span>
        </span>
      </td>
      <td className={`${td} ${line.paid ? "text-yellow" : "text-dim"}`}>{line.paid === null ? "plan" : money(line.paid)}</td>
      <td className={td}>{money(line.claudeEquiv)}</td>
    </tr>
  );
}

/** Decorative: the number is always written next to it. */
function Bar({ value }: { value: number }) {
  return (
    <span aria-hidden className="h-1 min-w-16 flex-1 overflow-hidden rounded-full bg-line">
      <span className="block h-full rounded-full bg-accent" style={{ width: `${Math.min(1, value) * 100}%` }} />
    </span>
  );
}

function DelegationRow({ label, d }: { label: string; d: Delegations }) {
  const unproven = d.applied - d.appliedWithProof;
  const warnings = [d.pending && `${d.pending} waiting`, unproven && `${unproven} applied without proof`, d.empty && `${d.empty} with no change`, d.failed && `${d.failed} didn't finish`].filter(Boolean);
  if (!d.total)
    return (
      <tr className="border-t border-line text-dim">
        <td className={td}>{label}</td>
        <td colSpan={7} className="py-2 pl-4">
          no delegations
        </td>
      </tr>
    );
  const rate = d.hitRate;
  return (
    <tr className="border-t border-line">
      <td className={td}>
        {label}
        {warnings.length > 0 && <span className="block text-xs text-yellow">⚠ {warnings.join(" · ")}</span>}
      </td>
      <td className={td}>{d.patches}</td>
      <td className={`${td} ${d.applied ? "text-green" : ""}`}>{d.applied}</td>
      <td className={`${td} ${d.discarded ? "text-red" : ""}`}>{d.discarded}</td>
      <td className={`${td} ${rate === null ? "text-dim" : rate >= 0.7 ? "text-green" : rate >= 0.4 ? "text-yellow" : "text-red"}`}>{rate === null ? "–" : percent(rate)}</td>
      <td className={`${td} ${d.testPassed === d.patches ? "text-green" : "text-yellow"}`}>
        {d.testPassed}/{d.patches}
      </td>
      <td className={`${td} text-yellow`}>{money(d.cost)}</td>
      <td className={`${td} text-dim`}>{d.costPerApplied === null ? "–" : money(d.costPerApplied)}</td>
    </tr>
  );
}

/** phx's ctrl+d: what each backend used today and what the routing saved. */
export function UsagePanel({ state, onRetry }: { state: UsageState; onRetry: () => void }) {
  const usage = state.status === "ready" ? state.usage : undefined;
  const total = usage?.lines.reduce((n, l) => n + l.tokens, 0) ?? 0;
  return (
    <div className="p-6">
      <div className="flex items-baseline justify-between gap-4">
        <h2 id="usage-title" className="text-lg font-bold text-accent">
          usage today
          {usage && <span className="ml-3 text-[13px] font-normal text-dim">{dayLabel(usage.day)}</span>}
        </h2>
        <EscClose />
      </div>

      {state.status === "loading" && (
        <p role="status" className="py-24 text-center text-dim">
          reading today&apos;s usage…
        </p>
      )}
      {state.status === "error" && (
        <div role="alert" className="py-20 text-center">
          <p className="text-red">{state.message}</p>
          <button onClick={onRetry} className="mt-4 rounded bg-selected px-3 py-1.5 font-bold hover:bg-line">
            Try again
          </button>
        </div>
      )}
      {usage && (
        <>
          <dl className="mt-5 grid gap-3 sm:grid-cols-3">
            <Tile label="PAID TODAY" value={money(usage.paidUsd)} caption="real spend" color={usage.paidUsd ? "text-yellow" : undefined} />
            <Tile label="SAVED" value={money(usage.savedUsd)} caption="DeepSeek + free at Opus" color={usage.savedUsd > 0 ? "text-green" : undefined} />
            <Tile label="IF IT WERE API" value={money(usage.lines.reduce((n, l) => n + l.claudeEquiv, 0))} caption="same tokens on Claude" />
          </dl>

          <Section title="BACKENDS">
            <table className="w-full tabular-nums">
              <thead className="text-xs text-dim">
                <tr>
                  {["backend", "requests", "tokens", "share", "paid", "as API"].map((h) => (
                    <th key={h} scope="col" className={th}>
                      {h}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {usage.lines.map((l) => (
                  <Backend key={l.label} line={l} total={total} reset={usage.freeReset} />
                ))}
              </tbody>
            </table>
          </Section>

          <Section title="CODE DELEGATION" note="DeepSeek patches">
            {usage.delegations.last30Days.total ? (
              <table className="w-full tabular-nums">
                <thead className="text-xs text-dim">
                  <tr>
                    {["period", "patches", "applied", "discarded", "hit rate", "tests ok", "cost", "per apply"].map((h) => (
                      <th key={h} scope="col" className={th}>
                        {h}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  <DelegationRow label="today" d={usage.delegations.today} />
                  <DelegationRow label="30 days" d={usage.delegations.last30Days} />
                </tbody>
              </table>
            ) : (
              <p className="text-dim">no delegations in the last 30 days</p>
            )}
          </Section>

          <p className="mt-7 border-t border-line pt-3 text-xs text-dim">
            &quot;as API&quot;: the same tokens priced on Claude (Opus 5.5; Sonnet/Haiku when that was the model). This computer only.
          </p>
        </>
      )}
    </div>
  );
}
