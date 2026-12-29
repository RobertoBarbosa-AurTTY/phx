"use client";

import { useEffect, useState } from "react";
import type { AgentRun, Block, TeamBlock } from "@/lib/engine";
import { elapsed } from "@/lib/format";
import { centerIn, doing, isQuiet } from "@/lib/team";
import { Icon } from "../icons";
import { Prose } from "./markdown";

const plural = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;

/** The time, each second while `on`. Before the first tick, 0: what depends on it is not shown yet. */
function useNow(on: boolean): number {
  const [now, setNow] = useState(0);
  useEffect(() => {
    const tick = () => setNow(Date.now());
    const first = setTimeout(tick);
    const every = on ? setInterval(tick, 1000) : undefined;
    return () => {
      clearTimeout(first);
      clearInterval(every);
    };
  }, [on]);
  return now;
}

const LOOK = {
  running: ["loading", "animate-spin text-accent motion-reduce:animate-none"],
  quiet: ["warning", "text-yellow"],
  ok: ["done", "text-green"],
  error: ["close", "text-red"],
  stopped: ["minus", "text-dim"],
} as const;

function Agent({ a, now }: { a: AgentRun; now: number }) {
  const [open, setOpen] = useState(false);
  const still = isQuiet(a, now);
  const [icon, color] = LOOK[still ? "quiet" : a.status];
  return (
    <li id={`agent-${a.id}`} className="border-t border-line">
      <button onClick={() => setOpen(!open)} aria-expanded={open} className="flex w-full items-start gap-2.5 px-4 py-2.5 text-left hover:bg-raised">
        <Icon name={icon} className={`mt-0.5 ${color}`} />
        <span className="min-w-0 flex-1">
          <span className="flex items-center gap-2.5">
            <b className="shrink-0 text-white">{a.name}</b>
            <span className="min-w-0 truncate">{a.task}</span>
            <span className="ml-auto shrink-0 text-xs text-dim tabular-nums">
              {plural(a.actions, "action")}
              {(a.endedAt ?? now) > 0 && ` · ${elapsed((a.endedAt ?? now) - a.startedAt)}`}
            </span>
          </span>
          <span className={`mt-0.5 block truncate text-xs ${still ? "text-yellow" : a.status === "error" ? "text-red" : "text-dim"}`}>{doing(a, now)}</span>
        </span>
        <Icon name="next" className={`mt-0.5 size-3.5 text-dim ${open ? "rotate-90" : ""}`} />
      </button>
      {open && (
        <div className="mr-4 mb-3 ml-10 space-y-2 text-xs">
          {a.log.length > 0 && (
            <ol className="rounded bg-bg px-3 py-2 leading-5">
              {a.log.map((l, i) => (
                <li key={i} className="flex gap-3">
                  <time className="shrink-0 text-dim tabular-nums">{new Date(l.at).toLocaleTimeString("en-GB")}</time>
                  <span className="min-w-0 break-words">{l.text}</span>
                </li>
              ))}
            </ol>
          )}
          {a.report && <Prose text={a.report} />}
        </div>
      )}
    </li>
  );
}

/** The agents of one request, where they were called; it changes in place while they work. */
export function Team({ b }: { b: TeamBlock }) {
  const now = useNow(b.agents.some((a) => a.status === "running"));
  const count = (test: (a: AgentRun) => boolean) => b.agents.filter(test).length;
  const totals = [
    [count((a) => a.status === "running" && !isQuiet(a, now)), "running", "text-accent"],
    [count((a) => isQuiet(a, now)), "quiet", "text-yellow"],
    [count((a) => a.status === "ok"), "done", "text-green"],
    [count((a) => a.status === "error"), "failed", "text-red"],
    [count((a) => a.status === "stopped"), "stopped", "text-dim"],
  ] as const;
  return (
    <section aria-label="Team" className={`overflow-hidden rounded-box border bg-panel ${b.agents.some((a) => a.status === "running") ? "border-accent" : "border-line"}`}>
      <h3 className="flex items-center gap-2.5 px-4 py-2.5">
        <Icon name="agent" className="text-accent" />
        <b className="text-white">Team</b>
        <span className="text-dim">{plural(b.agents.length, "agent")}</span>
        <span className="ml-auto flex gap-3 text-xs">
          {totals.map(([n, label, color]) => n > 0 && <span key={label} className={color}>{`${n} ${label}`}</span>)}
        </span>
      </h3>
      <ul>
        {b.agents.map((a) => (
          <Agent key={a.id} a={a} now={now} />
        ))}
      </ul>
    </section>
  );
}

/** One line above the message box while agents work, whatever part of the chat is on screen. */
export function TeamBar({ blocks }: { blocks: Block[] }) {
  const running = blocks.flatMap((b) => (b.kind === "team" ? b.agents.filter((a) => a.status === "running") : []));
  const now = useNow(running.length > 0);
  // The one that may need a look comes first.
  const byNews = running.toSorted((a, b) => Number(isQuiet(b, now)) - Number(isQuiet(a, now)) || b.lastAt - a.lastAt);
  const [first] = byNews;
  if (!first) return null;
  return (
    <button
      onClick={() => {
        const agent = document.getElementById(`agent-${first.id}`);
        const box = agent?.closest('[aria-label="Conversation"]');
        if (agent && box) centerIn(box, agent);
      }}
      aria-label={`${plural(running.length, "agent")} working: show in the chat`}
      className="mb-2 flex w-full shrink-0 items-center gap-2.5 rounded-box border border-line bg-raised px-3 py-1.5 text-left text-xs hover:bg-selected"
    >
      <Icon name="loading" className="size-3.5 animate-spin text-accent motion-reduce:animate-none" />
      <b className="shrink-0 text-white">{plural(running.length, "agent")} working</b>
      <span className="min-w-0 truncate text-dim">
        {byNews.map((a) => (
          <span key={a.id} className={isQuiet(a, now) ? "text-yellow" : ""}>{` · ${a.name}: ${doing(a, now)}`}</span>
        ))}
      </span>
      <span className="ml-auto shrink-0 text-accent">see ↑</span>
    </button>
  );
}
