import type { ReactNode } from "react";
import { type Execution, failed, isActive, isLive, LEAD, lookOf, type Member, type Run, type Seen, standing } from "@/lib/agentops";
import type { EngineState } from "@/lib/engine";
import { elapsed } from "@/lib/format";
import { lasted, State, stateText } from "./parts";

const ago = (at: number | undefined, now: number) => (at === undefined ? "–" : now ? `${elapsed(now - at)} ago` : "");
const plural = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;

interface RowProps {
  name: string;
  under: string;
  model: ReactNode;
  provider?: string;
  state: ReactNode;
  task: string;
  duration: string;
  last: string;
  picked: boolean;
  onPick: () => void;
}
function Row({ name, under, model, provider, state, task, duration, last, picked, onPick }: RowProps) {
  return (
    <tr onClick={onPick} aria-selected={picked} className="cursor-pointer border-b border-line/50 hover:bg-panel aria-selected:bg-selected">
      <td>
        <button className="max-w-full truncate font-bold text-white hover:text-accent">{name}</button>
        <small className="block truncate text-xs text-dim">{under}</small>
      </td>
      <td>
        {model}
        {provider && <small className="block text-xs text-dim">{provider}</small>}
      </td>
      <td>{state}</td>
      <td title={task}>{task || "–"}</td>
      <td className="text-right tabular-nums">{duration}</td>
      <td className="text-right tabular-nums">{last}</td>
    </tr>
  );
}

const unknown = <span className="text-dim">not reported</span>;

interface Props {
  run?: Run;
  runs: Run[];
  tabs: EngineState["app"]["tabs"];
  lead?: Seen;
  members: Member[];
  now: number;
  /** An execution, or `@` and the id of an agent that is not in this run. */
  picked?: string;
  onPick: (id: string) => void;
}
/** Who works now, on what and since when, and who is there to work. */
export function Live({ run, runs, tabs, lead, members, now, picked, onPick }: Props) {
  const all = runs.flatMap((r) => r.agents);
  const count = (is: (a: Execution) => boolean) => run?.agents.filter(is).length ?? 0;
  const here = new Set(run?.agents.map((a) => a.name));
  const rest = members.filter((m) => !here.has(m.id));
  const tiles: [number, string][] = [
    [members.length, "registered"],
    [runs.filter((r) => isActive(r, tabs)).length, "active"],
    [all.filter((a) => lookOf(a, now) === "running").length, "running"],
    [all.filter((a) => a.status === "waiting" || lookOf(a, now) === "quiet").length, "on hold"],
    [members.filter((m) => standing(m) === "idle" && !m.past.some(isLive)).length, "idle"],
    [count((a) => a.status === "ok"), "completed"],
    [count(failed), "failed"],
  ];
  return (
    <div className="min-w-0 flex-1 overflow-y-auto p-5 text-[13px]">
      <dl className="mb-4 grid grid-cols-[repeat(auto-fit,minmax(7.5rem,1fr))] gap-2.5">
        {tiles.map(([n, label]) => (
          <div key={label} className="flex flex-col-reverse rounded-box border border-line bg-panel px-3 py-2">
            <dt className="text-xs text-dim">{label}</dt>
            <dd className="text-[22px] leading-tight font-bold text-white">{n}</dd>
          </div>
        ))}
      </dl>
      <table className="w-full table-fixed text-left">
        <thead className="text-xs text-dim">
          <tr className="border-b border-line [&>th]:px-2.5 [&>th]:pb-1.5 [&>th]:font-normal">
            <th className="w-[18%]">agent</th>
            <th className="w-[15%]">model</th>
            <th className="w-[25%]">status</th>
            <th>task</th>
            <th className="w-24 text-right">duration</th>
            <th className="w-32 text-right">last activity</th>
          </tr>
        </thead>
        <tbody className="[&_td]:truncate [&_td]:px-2.5 [&_td]:py-2">
          {run && lead ? (
            <Row name="Orchestrator" under={run.lead.log.at(-1)?.text ?? "the conversation"} model={run.lead.model} provider={run.lead.provider} state={<State look={lead.look}>{lead.text}</State>} task={run.title} duration={lasted(run.lead, now)} last={ago(run.lead.lastAt, now)} picked={picked === LEAD} onPick={() => onPick(LEAD)} />
          ) : (
            <tr className="border-b border-line/50">
              <td>
                <b className="text-white">Orchestrator</b>
                <small className="block text-xs text-dim">the conversation</small>
              </td>
              <td className="text-dim">the one of the chat</td>
              <td>
                <State look="idle" />
              </td>
              <td colSpan={3} className="text-dim">
                Send a message in the chat: it shows here as it is answered.
              </td>
            </tr>
          )}
          {run?.agents.map((a) => (
            <Row
              key={a.id}
              name={members.find((m) => m.id === a.name)?.name ?? a.name}
              under={[a.attempts > 1 && `attempt ${a.attempts}`, a.actions > 0 && plural(a.actions, "action")].filter(Boolean).join(" · ") || "no action reported"}
              model={a.model ?? unknown}
              provider={a.provider}
              state={<State look={lookOf(a, now)}>{stateText(a, now)}</State>}
              task={a.task}
              duration={lasted(a, now)}
              last={ago(a.lastAt, now)}
              picked={a.id === picked}
              onPick={() => onPick(a.id)}
            />
          ))}
          {rest.map((m) => {
            const busy = m.past.find(isLive);
            return (
              <Row
                key={m.id}
                name={m.name}
                under={m.role ? m.role.can.join(", ") : "registered by itself"}
                model={m.role?.model ?? busy?.model ?? <span className="text-dim">–</span>}
                state={busy ? <State look={lookOf(busy, now)}>in another request</State> : <State look={standing(m)} />}
                task={busy?.task ?? ""}
                duration={busy ? lasted(busy, now) : "–"}
                last={ago(m.past[0]?.lastAt, now)}
                picked={picked === `@${m.id}`}
                onPick={() => onPick(`@${m.id}`)}
              />
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
