"use client";

import { useEffect, useRef, useState } from "react";
import type { ClosedTicket, DayHistory } from "@/lib/history";
import { EscClose } from "./esc-close";
import { compact } from "@/lib/format";

export type HistoryState = { status: "loading" } | { status: "error"; message: string } | { status: "ready"; history: DayHistory };
type Tab = "requests" | "tickets";

// Written as in the terminal (phoenix-a/src/ui/overlays/history.ts).
const clock = (iso: string) => {
  const d = new Date(iso);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
};
const lasted = (ms: number) => {
  const s = Math.round(ms / 1000);
  return ms <= 0 ? "" : s < 60 ? `${s}s` : `${Math.floor(s / 60)}m${String(s % 60).padStart(2, "0")}s`;
};
const tokens = (n: number) => (n <= 0 ? "" : compact(n));
const took = (m?: number) => (m === undefined ? "–" : m < 60 ? `${m}m` : `${Math.floor(m / 60)}h${String(m % 60).padStart(2, "0")}`);

const th = "sticky top-0 bg-panel pb-2 pl-4 text-right font-normal first:pl-0 first:text-left";
const td = "border-t border-line py-2 pl-4 text-right align-top first:pl-0 first:text-left";

/** phx's ctrl+h: today's requests of every AI, and the closed tickets of the project. */
export function HistoryPanel({ state, onRetry }: { state: HistoryState; onRetry: () => void }) {
  const [tab, setTab] = useState<Tab>("requests");
  const list = useRef<HTMLDivElement>(null);
  const history = state.status === "ready" ? state.history : undefined;
  const counts = { requests: history?.lines.length, tickets: history?.tickets.length };

  // The keys act on the list at once. Requests go down in time, so they open at the newest one.
  const ready = !!history;
  useEffect(() => {
    const el = list.current;
    if (!ready || !el) return;
    el.focus();
    el.scrollTop = tab === "requests" ? el.scrollHeight : 0;
  }, [ready, tab]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    // Tab switches, as in the terminal; Shift Tab still walks through the buttons.
    if (e.ctrlKey || e.altKey || e.metaKey || !((e.key === "Tab" && !e.shiftKey) || e.key === "ArrowLeft" || e.key === "ArrowRight")) return;
    e.preventDefault();
    setTab(tab === "requests" ? "tickets" : "requests");
  };

  return (
    <div className="p-6" onKeyDown={onKeyDown}>
      <div className="flex items-baseline justify-between gap-4">
        <h2 id="history-title" className="text-lg font-bold text-accent">
          {tab === "requests" ? "today's history" : "closed tickets"}
          {history && <span className="ml-3 text-[13px] font-normal text-dim">{tab === "requests" ? history.day.split("-").reverse().join("/") : history.project}</span>}
        </h2>
        <EscClose />
      </div>

      <div className="mt-3 flex items-center gap-2">
        <div role="tablist" aria-label="History" className="flex gap-1">
          {(["requests", "tickets"] as const).map((t) => (
            <button key={t} id={`history-${t}`} role="tab" aria-selected={t === tab} aria-controls="history-list" onClick={() => setTab(t)} className="group flex items-center gap-2 rounded px-2.5 py-1 hover:bg-selected aria-selected:bg-accent aria-selected:font-bold aria-selected:text-bg">
              {t}
              <span className="font-normal text-dim group-aria-selected:text-bg">{counts[t]}</span>
            </button>
          ))}
        </div>
        <span className="text-xs text-dim max-sm:hidden">
          <kbd className="font-bold text-text">tab</kbd> switches
        </span>
      </div>

      {/* One height for both tabs, so the panel stays still when they switch. */}
      <div ref={list} id="history-list" role="tabpanel" aria-labelledby={`history-${tab}`} tabIndex={0} className="mt-4 h-[min(22rem,48dvh)] overflow-y-auto outline-none">
        {state.status === "loading" && (
          <p role="status" className="py-24 text-center text-dim">
            reading today&apos;s history…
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
        {history && tab === "requests" && <Requests history={history} />}
        {history && tab === "tickets" && <Tickets tickets={history.tickets} />}
      </div>

      {history && (
        <div className="mt-4 min-h-14 border-t border-line pt-3 text-xs text-dim">
          {tab === "requests" ? (
            <ul className="space-y-1">
              {history.summary.map((s) => (
                <li key={s.ai} className="flex flex-wrap gap-x-4">
                  <span className="w-20 text-text">{s.ai}</span>
                  <span className="text-white">
                    {clock(s.first)}–{clock(s.last)}
                  </span>
                  <span>
                    {s.requests} request{s.requests === 1 ? "" : "s"}
                    {s.tokens > 0 && ` · ${compact(s.tokens)} tokens`}
                  </span>
                </li>
              ))}
            </ul>
          ) : (
            <p>
              <span className="text-green">{history.tickets.filter((t) => t.status === "done").length} done</span> · {history.tickets.filter((t) => t.status === "cancelled").length} cancelled · median <span className="text-white">{took(history.stats.median)}</span> · average{" "}
              <span className="text-white">{took(history.stats.average)}</span>
            </p>
          )}
        </div>
      )}
    </div>
  );
}

function Requests({ history }: { history: DayHistory }) {
  if (!history.lines.length) return <p className="py-24 text-center text-dim">no requests today</p>;
  return (
    <table className="w-full border-separate border-spacing-0 tabular-nums">
      <thead className="text-xs text-dim">
        <tr>
          <th scope="col" className={th}>
            time
          </th>
          <th scope="col" className={`${th} text-left!`}>
            AI
          </th>
          <th scope="col" className={`${th} text-left! max-sm:hidden`}>
            where
          </th>
          <th scope="col" className={th}>
            tokens
          </th>
          <th scope="col" className={th}>
            duration
          </th>
        </tr>
      </thead>
      <tbody>
        {history.lines.map((l, i) => (
          <tr key={i}>
            <td className={`${td} text-white`}>{clock(l.at)}</td>
            <td className={`${td} text-left! ${l.ok ? "" : "text-red"}`}>
              {l.ai}
              {!l.ok && " · failed"}
              <span className="block text-xs break-words text-dim sm:hidden">{l.where}</span>
            </td>
            <td className={`${td} text-left! break-words text-dim max-sm:hidden`}>{l.where}</td>
            <td className={`${td} text-white`}>{tokens(l.tokens)}</td>
            <td className={`${td} text-dim`}>{lasted(l.ms)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** A click opens what was asked and how it ended. */
function Tickets({ tickets }: { tickets: ClosedTicket[] }) {
  if (!tickets.length) return <p className="py-24 text-center text-dim">no finished tickets in this project yet</p>;
  return (
    <ul>
      {tickets.map((t) => {
        const done = t.status === "done";
        return (
          <li key={t.id} className="border-t border-line first:border-0">
            <details>
              <summary className="flex cursor-pointer list-none items-baseline gap-3 rounded px-1.5 py-2 hover:bg-selected [&::-webkit-details-marker]:hidden">
                <span className={done ? "text-green" : "text-red"}>
                  <span aria-hidden>{done ? "✓" : "✕"}</span>
                  <span className="sr-only">{t.status}</span>
                </span>
                <span className="w-7 shrink-0 text-dim">#{t.id}</span>
                <span className={`min-w-0 flex-1 break-words ${done ? "" : "text-dim"}`}>{t.title}</span>
                <span className="shrink-0 text-xs text-dim max-sm:hidden">{t.closed}</span>
                <span className="w-12 shrink-0 text-right text-white tabular-nums">{t.minutes === undefined ? "" : took(t.minutes)}</span>
              </summary>
              <div className="mb-3 ml-7 space-y-2 border-l-2 border-line pl-3 text-xs break-words whitespace-pre-line text-dim">
                <p className="sm:hidden">{t.closed}</p>
                {t.scope && <p>{t.scope}</p>}
                {t.result && (
                  <p>
                    <span className="font-bold text-text">{done ? "solution" : "reason"}</span> {t.result}
                  </p>
                )}
                {!t.scope && !t.result && <p>nothing was written in this ticket</p>}
              </div>
            </details>
          </li>
        );
      })}
    </ul>
  );
}
