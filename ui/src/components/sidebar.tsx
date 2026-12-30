import type { ReactNode } from "react";
import type { TabInfo, TicketRow } from "@/lib/engine";
import { History, type HistoryProps } from "./history";
import { Icon } from "./icons";

/** phx's box: the title sits on the border, so a long list scrolls inside, never the box itself. */
export function Box({ title, right, grow, children }: { title: string; right?: ReactNode; grow?: boolean; children: ReactNode }) {
  return (
    <section className={`relative rounded-box border border-line px-3 pt-4 pb-2.5 ${grow ? "min-h-24 flex-1" : "shrink-0"}`}>
      <h2 className="absolute -top-2.5 left-2.5 bg-panel px-1.5 text-xs font-bold tracking-wide text-text">{title}</h2>
      {right !== undefined && <span className="absolute -top-2.5 right-2.5 bg-panel px-1.5 text-xs text-dim">{right}</span>}
      {children}
    </section>
  );
}

export const row = "group flex w-full items-center gap-2 rounded px-1.5 py-1 text-left hover:bg-selected";

export function Sidebar({ tab, tickets, history, onNew, onTicket }: { tab?: TabInfo; tickets: TicketRow[]; history: HistoryProps; onNew: () => void; onTicket: (id?: number) => void }) {
  const open = tickets.filter((t) => t.status === "open");
  const used = tab ? tab.contextUsed / tab.contextWindow : 0;
  const on = tab?.mcp.filter((m) => m.status === "connected").length ?? 0;
  return (
    <aside id="sidebar" className="absolute inset-y-0 left-0 z-20 flex w-72 shrink-0 flex-col gap-5 overflow-hidden border-r border-line bg-panel p-3 pt-4 md:static">
      <button onClick={onNew} className="group flex shrink-0 items-center gap-2.5 rounded-box border border-line border-l-[3px] border-l-accent px-3 py-2 font-bold text-white hover:bg-selected">
        <Icon name="plus" glow="accent" />
        new conversation
      </button>

      <History {...history} />

      <Box
        title="TICKETS"
        right={
          <button onClick={() => onTicket()} className="text-yellow hover:underline">
            {open.length} open
          </button>
        }
      >
        <ul className="max-h-[7rem] overflow-y-auto">
          {!open.length && <li className="px-1.5 text-dim">no open tickets</li>}
          {open.map((t) => (
            <li key={t.id}>
              <button className={row} onClick={() => onTicket(t.id)} title={t.title}>
                <Icon name="ticket" glow="yellow" />
                <span className="text-dim">#{t.id}</span>
                <span className="truncate">{t.title}</span>
              </button>
            </li>
          ))}
        </ul>
      </Box>

      <Box title="CONTEXT">
        <dl className="grid grid-cols-[4rem_1fr] gap-y-1 px-1.5 text-dim">
          <dt>tokens</dt>
          <dd className="flex items-center gap-2.5" title={tab && `${tab.contextUsed.toLocaleString("en-US")} of ${tab.contextWindow.toLocaleString("en-US")}`}>
            <Meter value={Math.min(1, used)} label="context used" className="flex-1" />
            {Math.round(used * 100)}%
          </dd>
          <dt>files</dt>
          <dd className="min-w-0 truncate" title={tab?.files.join("\n")}>
            {tab?.files.length ? `${tab.files.length} · ${tab.files.at(-1)!.split("/").pop()}` : "none yet"}
          </dd>
          <dt>mcp</dt>
          <dd title={tab?.mcp.map((m) => `${m.name}: ${m.status}`).join("\n")}>{tab?.mcp.length ? `${on} of ${tab.mcp.length} on` : "1st message"}</dd>
        </dl>
      </Box>

      <Box title="TASKS" right={tab?.tasks.length ? `${tab.tasks.filter((t) => t.status === "completed").length}/${tab.tasks.length}` : undefined}>
        {tab?.tasks.length ? (
          <ul className="max-h-[8rem] overflow-y-auto">
            {tab.tasks.map((t, i) => (
              <li key={i} className={`flex items-start gap-2 px-1.5 py-0.5 ${t.status === "completed" ? "text-dim" : t.status === "in_progress" ? "text-white" : ""}`}>
                <Icon name={t.status === "completed" ? "done" : t.status === "in_progress" ? "doing" : "circle"} className={`mt-0.5 size-3.5 ${t.status === "completed" ? "text-green" : t.status === "in_progress" ? "text-accent" : "text-dim"}`} />
                {t.content}
              </li>
            ))}
          </ul>
        ) : (
          <p className="flex items-center gap-2 px-1.5 text-dim">
            <Icon name="circle" /> no tasks
          </p>
        )}
      </Box>
    </aside>
  );
}

export function Meter({ value, label, color = value > 0.9 ? "bg-accent" : value > 0.7 ? "bg-yellow" : "bg-green", className = "" }: { value: number; label: string; color?: string; className?: string }) {
  return (
    <span role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(value * 100)} className={`h-0.5 overflow-hidden rounded-full bg-line ${className}`}>
      <span className={`block h-full ${color}`} style={{ width: `${value * 100}%` }} />
    </span>
  );
}
