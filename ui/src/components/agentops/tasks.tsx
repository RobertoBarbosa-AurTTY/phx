import { useMemo } from "react";
import { type Member, type Part, partsOf, reasonOf, type Run, type Seen, seenPart } from "@/lib/agentops";
import { Note, State, under } from "./parts";

const COLUMNS = [
  ["Waiting", ["pending", "blocked"], "No task waits."],
  ["Running", ["running", "waiting", "quiet"], "No task runs."],
  ["Completed", ["ok"], "No task ended yet."],
  ["Failed or stopped", ["error", "timeout", "stopped", "lost"], "No task failed."],
] as const;

interface Props {
  run?: Run;
  active: boolean;
  members: Member[];
  now: number;
  picked?: string;
  onPick: (id: string) => void;
}
/** The parts of a request: what waits and for what, what runs, and what is done. */
export function Tasks({ run, active, members, now, picked, onPick }: Props) {
  const parts = useMemo(() => (run ? partsOf(run) : []), [run]);
  const all = parts.map((part): { part: Part; seen: Seen } => ({ part, seen: seenPart(part, parts, active, now) }));
  return (
    <div className="grid min-w-0 flex-1 grid-cols-[repeat(4,minmax(15rem,1fr))] content-start gap-3.5 overflow-auto p-5 text-[13px]">
      {COLUMNS.map(([name, looks, none]) => {
        const here = all.filter((x) => (looks as readonly string[]).includes(x.seen.look));
        return (
          <section key={name} aria-label={name} className="min-w-0">
            <h2 className="mb-2 font-bold text-white">
              {name} <span className="text-dim">{here.length}</span>
            </h2>
            {!here.length && <p className="text-dim">{none}</p>}
            <ul className="space-y-2.5">
              {here.map(({ part, seen }) => {
                const why = seen.look === "blocked" ? reasonOf(part, parts, active, now) : undefined;
                const tries = part.agents.length;
                return (
                  <li key={part.id}>
                    <button onClick={() => onPick(part.id)} aria-pressed={part.id === picked} className={`w-full rounded-box border border-line px-3.5 py-2.5 text-left hover:bg-selected ${part.id === picked ? "bg-selected" : "bg-panel"}`}>
                      <b className="block truncate text-white" title={part.title}>{part.number ? `#${part.number} ` : ""}{part.title}</b>
                      <span className="my-1 block truncate text-dim">{under(part, members)}</span>
                      <State look={seen.look}>{seen.text}</State>
                      {why && <Note>{why}</Note>}
                      {tries > 1 && <Note>Attempt {tries}. The one before {part.agents[tries - 2]!.report ? `said: ${part.agents[tries - 2]!.report}` : "did not end well."}</Note>}
                    </button>
                  </li>
                );
              })}
            </ul>
          </section>
        );
      })}
    </div>
  );
}
