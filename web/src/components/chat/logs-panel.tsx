"use client";

import { useLayoutEffect, useRef, useState } from "react";
import type { LogLine, LogsInfo } from "@/lib/engine";
import { Icon } from "../icons";
import type { DoAsk } from "./blocks";

const COLOR = { error: "text-red", warn: "text-yellow", info: "", stack: "text-red/70" };
const act = "group flex items-center gap-1.5 rounded px-2 py-0.5 text-dim hover:bg-selected hover:text-text";

/** phx's logs panel (/logs, /test): follows the end unless the user scrolled up. */
export function LogsPanel({ logs, lines, ask }: { logs: LogsInfo; lines: LogLine[]; ask: DoAsk }) {
  const [only, setOnly] = useState(false);
  const [picked, setPicked] = useState<number>();
  const view = useRef<HTMLDivElement>(null);
  const follow = useRef(true);
  const shown = only ? lines.filter((l) => l.level === "error" || l.level === "stack") : lines;
  useLayoutEffect(() => {
    const el = view.current!;
    if (follow.current) el.scrollTop = el.scrollHeight;
  }, [shown.at(-1)?.id, only]);
  return (
    <section aria-label="Logs" className="mx-auto mb-2 flex h-[34dvh] w-full shrink-0 flex-col rounded-lg border border-line bg-panel">
      <header className="flex flex-wrap items-center gap-1 border-b border-line px-3 py-1 text-xs">
        <span className={`mr-1 size-2 rounded-full ${logs.live ? "bg-green" : "bg-dim"}`} title={logs.live ? "running" : "ended"} />
        <b className="min-w-0 truncate text-white">{logs.spec}</b>
        {logs.score && (
          <span className="ml-2">
            <span className="text-green">{logs.score.pass} pass</span> <span className={logs.score.fail ? "text-red" : "text-dim"}>{logs.score.fail} fail</span>
          </span>
        )}
        <span className="ml-auto flex flex-wrap">
          {logs.tests && logs.score && logs.score.fail > 0 && (
            <button className={act} onClick={() => ask({ do: "action", id: "logs:fix" })}>
              <Icon name="tool" glow="green" className="size-3.5" /> fix
            </button>
          )}
          <button className={act} onClick={() => ask(picked === undefined ? { do: "action", id: "logs:investigate" } : { do: "investigate", line: picked })} title="Sends the marked line, or the last error, to the agent">
            <Icon name="search" glow="accent" className="size-3.5" /> investigate
          </button>
          <button className={`${act} aria-pressed:text-red`} aria-pressed={only} onClick={() => setOnly(!only)}>
            errors
          </button>
          <button className={act} onClick={() => ask({ do: "action", id: "logs:clear" })}>
            clear
          </button>
          <button className={act} onClick={() => ask({ do: "action", id: "logs:close" })} aria-label="Close the logs">
            <Icon name="close" glow="red" className="size-3.5" />
          </button>
        </span>
      </header>
      <div
        ref={view}
        tabIndex={0}
        role="log"
        aria-live="off"
        aria-label={logs.spec}
        onScroll={(e) => (follow.current = e.currentTarget.scrollHeight - e.currentTarget.scrollTop - e.currentTarget.clientHeight < 30)}
        className="min-h-0 flex-1 overflow-y-auto py-1 text-xs"
      >
        {shown.map((l) => (
          <p key={l.id} onClick={() => setPicked(picked === l.id ? undefined : l.id)} className={`cursor-pointer px-3 break-words whitespace-pre-wrap hover:bg-raised ${COLOR[l.level]} ${picked === l.id ? "bg-selected" : ""}`}>
            {l.text || " "}
          </p>
        ))}
        {!shown.length && <p className="px-3 text-dim">{only ? "no errors" : "waiting for the first line…"}</p>}
      </div>
    </section>
  );
}
