import { useMemo, useState } from "react";
import { type AgentEvent, type Filters, type Line, type Look, type Run, timeline } from "@/lib/agentops";
import { compact, money } from "@/lib/format";
import { clock, State, wordOf } from "./parts";

const MOST = 300;
const KINDS: Record<AgentEvent["kind"], string> = { registered: "registered", run: "asked", task: "task", dropped: "task removed", held: "held back", started: "started", action: "action", waiting: "waiting", resumed: "resumed", ended: "ended", reported: "report", used: "used" };
const STATES = ["running", "waiting", "ok", "error", "stopped", "resumable", "timeout", "lost"] as const;

function said(l: Line): { look: Look; event: string; detail: string } {
  switch (l.kind) {
    case "registered": return { look: "idle", event: KINDS.registered, detail: "a new agent is available" };
    case "run": return { look: "idle", event: KINDS.run, detail: l.title };
    case "task": return { look: "idle", event: `task ${l.status.replace("_", " ")}`, detail: `#${l.task} ${l.title}${l.needs.length ? ` · needs ${l.needs.map((n) => `#${n}`).join(", ")}` : ""}${l.owner ? ` · ${l.owner}` : ""}` };
    case "dropped": return { look: "idle", event: KINDS.dropped, detail: `#${l.task}` };
    case "held": return { look: "blocked", event: KINDS.held, detail: l.why };
    case "started": return { look: "running", event: KINDS.started, detail: l.task };
    case "action": return { look: "running", event: KINDS.action, detail: l.doing + (l.tokens === undefined ? "" : ` · ${compact(l.tokens)} tokens so far`) };
    case "waiting": return { look: "waiting", event: KINDS.waiting, detail: `for ${l.why}` };
    case "resumed": return { look: "running", event: KINDS.resumed, detail: "" };
    case "ended": {
      const look = l.limit ? "timeout" : l.status;
      return { look, event: wordOf(look), detail: l.limit ? `worked for more than ${l.limit} min` : (l.report ?? "") };
    }
    case "used": return { look: "idle", event: KINDS.used, detail: l.models.map((m) => `${m.model}: ${compact(m.input)} in, ${compact(m.output)} out, ${compact(m.cached)} from the cache${m.usd === undefined ? "" : ` · ≈ ${money(m.usd)}`}`).join(" · ") };
    case "reported": return { look: "idle", event: KINDS.reported, detail: l.report };
  }
}

interface PickProps {
  name: string;
  value?: string;
  options: readonly (readonly [string, string])[];
  onChange: (value: string | undefined) => void;
}
const Pick = ({ name, value, options, onChange }: PickProps) => (
  <select aria-label={name} value={value ?? ""} onChange={(e) => onChange(e.target.value || undefined)} className="cursor-pointer rounded-lg border border-line bg-bg px-2.5 py-1 text-xs hover:bg-selected">
    <option value="">{name}</option>
    {options.map(([v, label]) => (
      <option key={v} value={v}>
        {label}
      </option>
    ))}
  </select>
);

/** Everything that was written down, the newest first. */
export function Timeline({ events, runs, run }: { events: AgentEvent[]; runs: Run[]; run: Run }) {
  const [filters, setFilters] = useState<Filters>({});
  const [every, setEvery] = useState(false);
  const scope = useMemo(() => (every ? runs : [run]), [every, runs, run]);
  const lines = useMemo(() => timeline(events, scope, filters, every), [events, scope, filters, every]);
  const options = (of: "name" | "provider" | "model") => [...new Set(scope.flatMap((r) => [r.lead, ...r.agents].flatMap((a) => a[of] ?? [])))].sort().map((v) => [v, v] as const);
  // Numbers start over in each conversation: across requests they would mix.
  const tasks = every ? [] : run.tasks.map((t) => [t.number, `#${t.number} ${t.title}`] as const);
  const set = (key: keyof Filters) => (value: string | undefined) => setFilters({ ...filters, [key]: value });
  return (
    <div className="min-w-0 flex-1 overflow-y-auto p-5 text-[13px]">
      <div className="mb-3 flex flex-wrap items-center gap-2.5">
        <Pick name="all agents" value={filters.agent} options={options("name")} onChange={set("agent")} />
        <Pick name="all tasks" value={filters.task} options={tasks} onChange={set("task")} />
        <Pick name="all providers" value={filters.provider} options={options("provider")} onChange={set("provider")} />
        <Pick name="all models" value={filters.model} options={options("model")} onChange={set("model")} />
        <Pick name="all events" value={filters.kind} options={Object.entries(KINDS)} onChange={set("kind")} />
        <Pick name="all statuses" value={filters.status} options={STATES.map((s) => [s, wordOf(s)] as const)} onChange={set("status")} />
        <label className="flex cursor-pointer items-center gap-1.5 text-xs text-dim">
          <input type="checkbox" checked={every} onChange={(e) => (setEvery(e.target.checked), setFilters({ ...filters, task: undefined }))} className="accent-accent" />
          every request
        </label>
        <span className="ml-auto text-xs text-dim">{lines.length > MOST ? `the last ${MOST} of ${lines.length} events` : `${lines.length} event${lines.length === 1 ? "" : "s"}`}</span>
      </div>
      <table className="w-full table-fixed text-left">
        <thead className="text-xs text-dim">
          <tr className="border-b border-line [&>th]:px-2.5 [&>th]:pb-1.5 [&>th]:font-normal">
            <th className="w-24">time</th>
            <th className="w-[18%]">agent</th>
            <th className="w-48">event</th>
            <th>detail</th>
            <th className="w-[15%]">model</th>
          </tr>
        </thead>
        <tbody>
          {lines.slice(0, MOST).map((l, i) => {
            const { look, event, detail } = said(l);
            return (
              <tr key={lines.length - i} className="border-b border-line/50 hover:bg-panel [&>td]:truncate [&>td]:px-2.5 [&>td]:py-1.5">
                <td className="text-dim tabular-nums" title={new Date(l.at).toLocaleString()}>{clock(l.at)}</td>
                <td className="text-white">{l.who?.name ?? l.agent}</td>
                <td>
                  {/* What happened then: it does not spin. */}
                  {look === "running" || look === "idle" ? <span className="pl-5">{event}</span> : <State look={look}>{event}</State>}
                </td>
                <td title={detail}>{detail}</td>
                <td className="text-dim">{l.who?.model ?? l.who?.provider}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {!lines.length && <p className="p-6 text-center text-dim">No event fits these filters.</p>}
    </div>
  );
}
