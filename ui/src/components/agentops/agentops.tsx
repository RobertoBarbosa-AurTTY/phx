import { type ReactNode, useMemo, useState } from "react";
import { coordinator, isActive, LEAD, membersOf, partsOf, runsOf, tryOut } from "@/lib/agentops";
import { DRAFT } from "@/lib/draft";
import type { Ask, EngineState } from "@/lib/engine";
import { push } from "@/lib/router";
import { useNow } from "../chat/team";
import { PageFrame } from "../page-frame";
import { useEngine } from "../use-engine";
import { Agents, type Drafts } from "./agents";
import { Costs } from "./costs";
import { RunGraph } from "./graph";
import { Live } from "./live";
import { clock, Details, MemberDetails, TaskDetails } from "./parts";
import { Tasks } from "./tasks";
import { Timeline } from "./timeline";
import { useAgentEvents } from "./use-agent-events";

const VIEWS = ["live", "graph", "tasks", "timeline", "costs", "agents"] as const;
type View = (typeof VIEWS)[number];
const Middle = ({ children }: { children: ReactNode }) => <p role="status" className="grid min-w-0 flex-1 place-items-center p-6 text-center text-dim">{children}</p>;

/** Who works, who coordinates, on what and since when: in this and in past requests. */
export function AgentOpsPage() {
  const { state, down, ask } = useEngine();
  return <PageFrame current="/agentops">{state ? <Watch state={state} ask={ask} /> : <Middle>{down ?? ""}</Middle>}</PageFrame>;
}

function Watch({ state, ask }: { state: EngineState; ask: (what: Ask) => Promise<string | undefined> }) {
  const { seen, error } = useAgentEvents(state.app.agentEvents);
  const runs = useMemo(() => (seen ? runsOf(seen) : []), [seen]);
  const members = useMemo(() => (seen ? membersOf(seen, runs) : []), [seen, runs]);
  const [view, setView] = useState<View>("live");
  /** None: the newest, also when another one starts. */
  const [chosen, setChosen] = useState<string>();
  const [picked, setPicked] = useState<string>();
  const [drafts, setDrafts] = useState<Drafts>({});
  const [refused, setRefused] = useState<string>();
  const run = runs.find((r) => r.id === chosen) ?? runs[0];
  const tab = state.app.tabs.find((t) => t.id === run?.tab);
  const now = useNow(runs.some((r) => isActive(r, state.app.tabs)));

  if (!seen) return <Middle>{error || "Reading what the agents did…"}</Middle>;
  const lead = run && coordinator(run, tab);
  const agent = run?.agents.find((a) => a.id === picked);
  const member = members.find((m) => picked === `@${m.id}`);
  const trial = tryOut(seen.team);
  const none = <Middle>Nothing was asked yet. Send a message in the chat, and it shows here.</Middle>;
  const pick = (id: string) => setPicked(id === picked ? undefined : id);
  const watching = view === "live" || view === "graph" || view === "tasks";
  const active = !!run && isActive(run, state.app.tabs);
  const parts = run ? partsOf(run) : [];
  const part = parts.find((p) => p.number && p.id === picked);
  // Work handed to another program runs inside a tool of the conversation: only the whole answer stops it.
  const stop = agent && agent.provider === run?.lead.provider ? () => void ask({ do: "stopagent", id: agent.id }).then(setRefused) : undefined;
  // phx stops only the tab in use.
  const stoppable = run && tab && tab.id === state.tab.id && isActive(run, state.app.tabs);
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="shrink-0 border-b border-line px-5 pt-3 text-[13px]">
        <div className="flex h-7 items-center gap-3">
          <h1 className="text-[15px] font-bold text-white">AgentOps</h1>
          {run && <select value={run.id} onChange={(e) => (setChosen(e.target.value === runs[0]!.id ? undefined : e.target.value), setPicked(undefined))} aria-label="Request" className="min-w-0 max-w-[60%] cursor-pointer truncate rounded bg-bg text-dim outline-none hover:text-white">
            {runs.map((r) => (
              <option key={r.id} value={r.id}>
                {new Date(r.startedAt).toLocaleDateString("en-GB", { day: "2-digit", month: "2-digit" })} {clock(r.startedAt)} · {r.project} · {r.title.slice(0, 80) || "started by itself"}
              </option>
            ))}
          </select>}
          <p role="status" className="ml-auto text-xs whitespace-nowrap text-red">{refused ?? error}</p>
          {trial && (
            <button onClick={() => (sessionStorage.setItem(DRAFT, trial), push("/"))} title="Writes a request to the team in the chat box. Nothing is sent until you send it" className="rounded-lg border border-line px-3 py-1 text-xs whitespace-nowrap hover:bg-selected">
              Try the team
            </button>
          )}
          {stoppable && (
            <button onClick={() => void ask({ do: "interrupt", tab: tab.id }).then(setRefused)} title="Ends the answer and every agent of this conversation" className="rounded-lg border border-line px-3 py-1 text-xs whitespace-nowrap text-red hover:bg-selected">
              Stop all
            </button>
          )}
        </div>
        <nav aria-label="Views" className="mt-1.5 flex gap-5">
          {VIEWS.map((v) => (
            <button key={v} aria-current={v === view ? "page" : undefined} onClick={() => setView(v)} className="border-b-2 border-transparent pb-1.5 text-dim capitalize hover:text-text aria-[current=page]:border-accent aria-[current=page]:font-bold aria-[current=page]:text-white">
              {v}
            </button>
          ))}
        </nav>
      </div>
      <div className="flex min-h-0 flex-1">
        {view === "live" && <Live run={run} runs={runs} tabs={state.app.tabs} members={members} lead={lead} now={now} picked={picked} onPick={pick} />}
        {view === "graph" && <RunGraph run={run} active={active} lead={lead} members={members} now={now} picked={picked} onPick={pick} />}
        {view === "tasks" && (run ? <Tasks run={run} active={active} members={members} now={now} picked={picked} onPick={pick} /> : none)}
        {view === "timeline" && (run ? <Timeline events={seen.events} runs={runs} run={run} /> : none)}
        {view === "costs" && <Costs runs={runs} run={run} members={members} />}
        {view === "agents" && <Agents team={seen.team} members={members} models={state.app.models} drafts={drafts} onDrafts={setDrafts} />}
        {watching && run && picked === LEAD && <Details a={run.lead} seen={lead} now={now} />}
        {watching && agent && <Details a={agent} now={now} onStop={stop} />}
        {watching && part && <TaskDetails part={part} parts={parts} active={active} members={members} now={now} onPick={setPicked} />}
        {watching && member && <MemberDetails m={member} now={now} />}
      </div>
      <footer className="flex h-[30px] shrink-0 items-center gap-6 overflow-hidden border-t border-line px-5 text-xs whitespace-nowrap text-dim">
        {view === "graph" && <span>┄┄ {parts.length ? "handed the work to" : "may hand work to"}</span>}
        {view === "graph" && parts.some((p) => p.needs.length) && <span><span className="text-accent">→</span> must end before</span>}
        {view === "tasks" && <span>phx refuses an agent whose task waits for another. At most 3 at the same time, and 2 failures for each task</span>}
        {view === "timeline" && <span>Texts are masked and cut before they are kept</span>}
        {view === "costs" && <span>≈ tokens × price list, with the hour's price · plan: in the Claude subscription · tokens of an agent: its last context and what it wrote, as Claude Code counts them</span>}
        {view === "agents" && <span>One that is off is never offered to the orchestrator</span>}
        {watching && view !== "tasks" && <span>quiet: no new action for 90 s. It may be a long test or a stall.</span>}
        {watching && view !== "tasks" && <span>not followed: it never said it ended, and this window is not the one that started it</span>}
      </footer>
    </div>
  );
}
