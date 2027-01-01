import { type ReactNode, useMemo, useState } from "react";
import { coordinator, inReach, isActive, isLive, LEAD, lineOf, type Look, membersOf, onDeepSeek, partsOf, type Run, runsOf, tally, tryOut } from "@/lib/agentops";
import { DRAFT } from "@/lib/draft";
import type { Ask, EngineState } from "@/lib/engine";
import { push } from "@/lib/router";
import { useNow } from "../chat/team";
import { Icon } from "../icons";
import { PageFrame } from "../page-frame";
import { useEngine } from "../use-engine";
import { Agents, type Drafts } from "./agents";
import { Costs } from "./costs";
import { LeadDetails, MemberDetails, PartDetails } from "./details";
import { Now } from "./now";
import { clock } from "./parts";
import { Timeline } from "./timeline";
import { useAgentEvents } from "./use-agent-events";

const VIEWS = ["now", "history", "costs", "team"] as const;
type View = (typeof VIEWS)[number];
const Middle = ({ children }: { children: ReactNode }) => <p role="status" className="grid min-w-0 flex-1 place-items-center p-6 text-center text-dim">{children}</p>;

/** Who works, who coordinates, on what and since when: in this and in past requests. */
export function AgentOpsPage() {
  const { state, down, ask } = useEngine();
  return <PageFrame current="/agentops">{state ? <Watch state={state} ask={ask} /> : <Middle>{down ?? ""}</Middle>}</PageFrame>;
}

const BAR: Partial<Record<Look, string>> = { ok: "bg-green", resumable: "bg-accent", running: "bg-blue", quiet: "bg-yellow", waiting: "bg-yellow", error: "bg-red", timeout: "bg-red" };
const titleOf = (r: Run) => r.title || "Started by itself";

/** How the request goes, in one line. */
function Summary({ run, looks, tasks, others, elsewhere, onElsewhere }: { /** Agents of other requests that can go on. */ elsewhere: number; onElsewhere: () => void; run: Run; looks: Look[]; /** Every part is a task of the list. */ tasks: boolean; /** Other requests at work. */ others: number }) {
  const n = tally(looks);
  return (
    <p className="mt-2 flex flex-wrap items-center gap-x-3.5 gap-y-1 text-[13px]">
      {looks.length > 0 && (
        <>
          <span aria-hidden className="flex gap-1">
            {looks.map((l, i) => (
              <i key={i} className={`h-1.5 rounded-full ${BAR[l] ?? "bg-line"}`} style={{ width: Math.max(6, Math.min(34, 240 / looks.length)) }} />
            ))}
          </span>
          <span>
            <b className="text-white">
              {n.done} of {looks.length}
            </b>{" "}
            {tasks ? "tasks" : "parts"} done
          </span>
        </>
      )}
      {n.working > 0 && <span className="text-blue">{n.working} working</span>}
      {n.waiting > 0 && <span className="text-yellow">{n.waiting} waiting for you</span>}
      {n.failed > 0 && <span className="text-red">{n.failed} failed</span>}
      {n.next > 0 && <span className="text-dim">{n.next} up next</span>}
      {n.resumable > 0 && <span className="text-accent">{n.resumable} resumable</span>}
      {n.stopped > 0 && <span className="text-dim">{n.stopped} stopped</span>}
      <span className="text-dim">
        {run.project} · {clock(run.startedAt)}
      </span>
      {others > 0 && <span className="text-blue">{others} other request{others === 1 ? "" : "s"} at work</span>}
      {elsewhere > 0 && (
        <button onClick={onElsewhere} title="Shows the request they are of" className="text-accent hover:underline">
          {elsewhere} resumable in other requests
        </button>
      )}
    </p>
  );
}

function Watch({ state, ask }: { state: EngineState; ask: (what: Ask) => Promise<string | undefined> }) {
  const { tabs, active: open } = state.app;
  const { seen, error } = useAgentEvents(state.app.agentEvents);
  const runs = useMemo(() => (seen ? runsOf(seen) : []), [seen]);
  const members = useMemo(() => (seen ? membersOf(seen, runs) : []), [seen, runs]);
  const [view, setView] = useState<View>("now");
  /** None: the newest, also when another one starts. */
  const [chosen, setChosen] = useState<string>();
  /** None: who is at work. `null`: closed by the user. */
  const [choice, setChoice] = useState<string | null>();
  const [drafts, setDrafts] = useState<Drafts>({});
  const [refused, setRefused] = useState<string>();
  const run = runs.find((r) => r.id === chosen) ?? runs[0];
  const parts = useMemo(() => (run ? partsOf(run) : []), [run]);
  const working = runs.filter((r) => isActive(r, tabs));
  const now = useNow(working.length > 0);

  if (!seen) return <Middle>{error || "Reading what the agents did…"}</Middle>;
  const at = tabs.findIndex((t) => t.id === run?.tab);
  const tab = tabs[at];
  const active = !!run && working.includes(run);
  const lead = run && coordinator(run, tab);
  // Its answer may have ended while agents go on: the request did not.
  const leader = run && (active ? { ...run.lead, status: "running" as const, endedAt: undefined } : run.lead);
  const picked = choice === undefined ? (parts.find((p) => p.agents.some(isLive)) ?? parts.find((p) => p.agents.at(-1)?.cut))?.id : (choice ?? undefined);
  const part = parts.find((p) => p.id === picked);
  const member = members.find((m) => picked === `@${m.id}`);
  const deepseek = run && active ? run.lead.provider === "deepseek" : onDeepSeek(state.tab.model);
  const trial = tryOut(seen.team);
  const agent = part?.agents.at(-1);
  // Work handed to another program runs inside a tool of the conversation: only the whole answer stops it.
  const stop = agent && agent.provider === run?.lead.provider ? () => void ask({ do: "stopagent", id: agent.id }).then(setRefused) : undefined;
  const cut = (of: Run) => of.agents.filter((a) => a.cut);
  const paused = run ? cut(run) : [];
  const elsewhere = runs.filter((r) => r !== run && cut(r).length);
  const onCut = (what: "resumeagents" | "dropagents", ids: string[]) => void ask({ do: what, ids }).then(setRefused);
  const answer = tab && (() => void (at === open ? Promise.resolve(undefined) : ask({ do: "action", id: `tab:${at}` })).then((no) => (no ? setRefused(no) : push("/"))));
  const none = <Middle>Nothing was asked yet. Send a message in the chat, and it shows here.</Middle>;
  return (
    <div className={`relative flex min-h-0 flex-1 flex-col ${view === "now" ? "agentops-sea" : ""}`}>
      {view === "now" && (
        <Now run={run} leader={leader} parts={parts} active={active} lead={lead} members={members} deepseek={deepseek} now={now} picked={picked} onPick={(id) => setChoice(id === picked ? null : id)} onAnswer={answer} onModels={() => setView("team")} right={parts.length || picked !== undefined ? 356 : 0} />
      )}
      <header className="relative z-10 flex shrink-0 items-start gap-4 px-6 pt-4 pb-3">
        <div className="min-w-0 flex-1">
          {run ? (
            <>
              <h1 className="relative flex w-fit max-w-full items-center gap-2 rounded text-[20px] font-bold tracking-tight text-white focus-within:outline-2 focus-within:outline-accent">
                <span className="truncate">{titleOf(run)}</span>
                <Icon name="chevron" className="text-dim" />
                <select value={run.id} onChange={(e) => (setChosen(e.target.value === runs[0]!.id ? undefined : e.target.value), setChoice(undefined))} aria-label="Request" title="Choose another request" className="absolute inset-0 w-full cursor-pointer text-[13px] opacity-0">
                  {runs.map((r) => (
                    <option key={r.id} value={r.id}>
                      {working.includes(r) ? "▶ " : cut(r).length ? "⏸ " : ""}
                      {new Date(r.startedAt).toLocaleDateString("en-GB", { day: "2-digit", month: "2-digit" })} {clock(r.startedAt)} · {r.project} · {titleOf(r).slice(0, 80)}
                    </option>
                  ))}
                </select>
              </h1>
              <Summary run={run} looks={parts.map((p) => lineOf(p, parts, active, now).look)} tasks={parts.every((p) => p.number)} others={working.filter((r) => r !== run).length} elsewhere={elsewhere.flatMap(cut).length} onElsewhere={() => (setChosen(elsewhere[0]!.id), setChoice(undefined))} />
            </>
          ) : (
            <>
              <h1 className="text-[20px] font-bold tracking-tight text-white">The team is ready</h1>
              <p className="mt-1.5 text-[13px]">Ask for something in the chat, and see here who takes each part.</p>
            </>
          )}
          {(refused ?? error) && <p role="alert" className="mt-1 text-xs text-red">{refused ?? error}</p>}
        </div>
        <nav aria-label="Views" className="flex shrink-0 gap-1 rounded-[9px] bg-panel p-[3px] text-xs">
          {VIEWS.map((v) => (
            <button key={v} aria-current={v === view ? "page" : undefined} onClick={() => setView(v)} className="rounded-[7px] px-3 py-1 text-dim capitalize hover:text-text aria-[current=page]:bg-selected aria-[current=page]:text-white">
              {v}
            </button>
          ))}
        </nav>
        {/* The engine says no to more than may work. */}
        {paused.length > 1 && (
          <button onClick={() => onCut("resumeagents", paused.slice(0, 3).map((a) => a.id))} title="Their conversation opens, and each goes on from where it was. At most 3 work at the same time" className="shrink-0 rounded-lg bg-accent px-3 py-1.5 text-xs font-bold text-bg hover:brightness-110">
            Resume {Math.min(3, paused.length)} agents
          </button>
        )}
        {/* phx stops only the tab in use. */}
        {active && tab?.id === state.tab.id ? (
          <button onClick={() => void ask({ do: "interrupt", tab: tab.id }).then(setRefused)} title="Ends the answer and every agent of this conversation" className="shrink-0 rounded-lg border border-line px-3 py-1.5 text-xs text-red hover:bg-selected">
            Stop all
          </button>
        ) : (
          trial && (
            <button onClick={() => (sessionStorage.setItem(DRAFT, trial), push("/"))} title="Writes a request to the team in the chat box. Nothing is sent until you send it" className={`shrink-0 rounded-lg px-3 py-1.5 text-xs ${run ? "border border-line hover:bg-selected" : "bg-accent font-bold text-bg hover:brightness-110"}`}>
              Try the team
            </button>
          )
        )}
      </header>
      <div className={`relative flex min-h-0 flex-1 ${view === "now" ? "pointer-events-none" : ""}`}>
        {view === "now" && (
          <>
            {leader && lead && picked === LEAD && <LeadDetails a={leader} seen={lead} now={now} />}
            {part && <PartDetails part={part} parts={parts} active={active} members={members} now={now} onStop={stop} onCut={(what, id) => onCut(what, [id])} />}
            {member?.role && <MemberDetails m={member} reach={inReach(member.role, deepseek)} now={now} />}
          </>
        )}
        {view === "history" && (run ? <Timeline events={seen.events} runs={runs} run={run} /> : none)}
        {view === "costs" && <Costs runs={runs} run={run} members={members} />}
        {view === "team" && <Agents team={seen.team} members={members} models={state.app.models} drafts={drafts} onDrafts={setDrafts} />}
      </div>
      {view !== "now" && (
        <footer className="flex h-[30px] shrink-0 items-center gap-6 overflow-hidden border-t border-line px-6 text-xs whitespace-nowrap text-dim">
          {view === "history" && <span>Texts are masked and cut before they are kept</span>}
          {view === "costs" && <span>≈ tokens × price list, with the hour's price · plan: in the Claude subscription · tokens of an agent: its last context and what it wrote, as Claude Code counts them</span>}
          {view === "team" && <span>One that is off is never offered to the orchestrator</span>}
        </footer>
      )}
    </div>
  );
}
