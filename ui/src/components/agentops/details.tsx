import type { ReactNode } from "react";
import { type Execution, failed, isLive, lineOf, type Look, lookOf, type Member, type Part, reasonOf, type Seen, standing } from "@/lib/agentops";
import { compact } from "@/lib/format";
import { Icon } from "../icons";
import { clock, faceOf, lasted, State, TONE, WHY, wordOf } from "./parts";

const Note = ({ children }: { children: ReactNode }) => <p className="mt-3 border-l-2 border-yellow pl-2.5 break-words">{children}</p>;
const Section = ({ name, children }: { name: string; children: ReactNode }) => (
  <section className="mt-5">
    <h3 className="mb-1.5 font-bold text-white">{name}</h3>
    {children}
  </section>
);

interface CardProps {
  icon: Parameters<typeof Icon>[0]["name"];
  name: string;
  under: string;
  action?: ReactNode;
  children: ReactNode;
}
/** What is known of what was picked, floating over the drawing. */
function Card({ icon, name, under, action, children }: CardProps) {
  return (
    <aside aria-label={name} className="pointer-events-auto absolute top-2 right-4 max-h-[calc(100%-4.5rem)] w-[340px] overflow-y-auto rounded-[14px] border border-line bg-panel/95 p-5 text-[13px]">
      <header className="flex items-center gap-3">
        <span className="grid size-9 shrink-0 place-items-center rounded-[10px] bg-raised">
          <Icon name={icon} className="size-[18px]" />
        </span>
        <div className="min-w-0 flex-1">
          <h2 className="truncate text-[15px] font-bold text-white">{name}</h2>
          <p className="truncate text-xs text-dim">{under}</p>
        </div>
        {action}
      </header>
      {children}
    </aside>
  );
}

const Number = ({ value, what }: { value?: string; what: string }) => (
  <div className="flex flex-col-reverse" title={value === undefined ? "Not reported" : undefined}>
    <dt className="text-xs text-dim">{what}</dt>
    <dd className="text-[17px] font-bold text-white tabular-nums">{value ?? "–"}</dd>
  </div>
);

function Work({ a, now }: { a: Execution; now: number }) {
  return (
    <>
      <dl className="mt-4 grid grid-cols-3 border-y border-line py-3">
        <Number value={lasted(a, now)} what={isLive(a) ? "so far" : "in all"} />
        <Number value={a.actions ? String(a.actions) : undefined} what={a.actions === 1 ? "action" : "actions"} />
        <Number value={a.tokens === undefined ? undefined : compact(a.tokens)} what="tokens" />
      </dl>
      {a.report && (
        <Section name={failed(a) ? "Error" : "Report"}>
          <p className={`break-words ${failed(a) ? "text-red" : ""}`}>{a.report}</p>
        </Section>
      )}
      <Section name="What it did">
        {a.log.length ? (
          <ol className="space-y-1.5 text-xs">
            {a.log.slice(-50).toReversed().map((l, i) => (
              <li key={a.log.length - i} className="flex gap-3">
                <time className="shrink-0 text-dim tabular-nums">{clock(l.at)}</time>
                <span className="min-w-0 break-words">{l.text}</span>
              </li>
            ))}
          </ol>
        ) : (
          <p className="text-dim">No action reported.</p>
        )}
      </Section>
    </>
  );
}

const Doing = ({ look, children }: { look: Look; children: ReactNode }) => <p className={`mt-0.5 text-xs break-words ${TONE[look]}`}>{children}</p>;

export function LeadDetails({ a, seen, now }: { a: Execution; seen: Seen; now: number }) {
  return (
    <Card icon="lead" name="Orchestrator" under={[a.model, a.provider].filter(Boolean).join(" · ")}>
      <p className="mt-4 break-words text-white">{a.task || "Started by itself"}</p>
      <Doing look={seen.look}>{seen.text ?? wordOf(seen.look)}</Doing>
      <Work a={a} now={now} />
    </Card>
  );
}

interface PartProps {
  part: Part;
  parts: Part[];
  active: boolean;
  members: Member[];
  now: number;
  /** None: this agent cannot be stopped alone. */
  onStop?: () => void;
  /** Goes on with an agent that was cut short, or forgets it. */
  onCut: (what: "resumeagents" | "dropagents", id: string) => void;
}
/** A part of the request, with who works on it, what it waits for and what waits for it. */
export function PartDetails({ part, parts, active, members, now, onStop, onCut }: PartProps) {
  const last = part.agents.at(-1);
  const id = last?.name ?? part.owner;
  const who = members.find((m) => m.id === id);
  const { look, text } = lineOf(part, parts, active, now);
  const needs = parts.filter((p) => p.number && part.needs.includes(p.number));
  const next = parts.filter((p) => part.number && p.needs.includes(part.number));
  const list = (of: Part[]) => of.map((p) => <p key={p.id} className="break-words">{`#${p.number} ${p.title}`}</p>);
  const stop = onStop && last && isLive(last) && (
    <button onClick={onStop} title="Ends this agent. The conversation and the others go on" className="rounded-lg border border-line px-3 py-1 text-xs text-red hover:bg-selected">
      Stop
    </button>
  );
  const resume = last?.cut && (
    <button onClick={() => onCut("resumeagents", last.id)} title="Its conversation opens, and the agent goes on from where it was" className="rounded-lg bg-accent px-3 py-1 text-xs font-bold text-bg hover:brightness-110">
      Resume
    </button>
  );
  return (
    <Card icon={faceOf(id)} name={who?.name ?? id ?? "Nobody yet"} under={last ? `${last.model ?? "model not reported"} · ${last.provider}` : (who?.role?.model ?? "no agent took it")} action={stop || resume}>
      <p className="mt-4 break-words text-white">
        {part.number && `#${part.number} `}
        {part.title}
      </p>
      <Doing look={look}>{text}</Doing>
      {look === "blocked" && <Note>{reasonOf(part, parts, active, now)}</Note>}
      {look === "quiet" && <Note>No new action for 90 s. It may be a long test or a stall.</Note>}
      {last?.cut && (
        <Note>
          It was cut short, by closing phx or stopping its conversation. It goes on with all that it knew
          {last.cut.minutes ? `, and with ${Math.max(0, last.cut.minutes - Math.floor(last.cut.worked_ms / 60_000))} of its ${last.cut.minutes} min left` : ""}.{" "}
          <button onClick={() => onCut("dropagents", last.id)} className="text-dim underline hover:text-text">
            Forget it
          </button>
        </Note>
      )}
      {look === "lost" && <Note>It never said it ended, and this window is not the one that started it.</Note>}
      {part.held && <Note>phx did not let an agent start: {part.held}</Note>}
      {last && <Work a={last} now={now} />}
      {part.agents.length > 1 && (
        <Section name="Before this one">
          {part.agents.slice(0, -1).toReversed().map((a) => (
            <div key={a.id} className="mb-2">
              <State look={lookOf(a, now)}>{`${members.find((m) => m.id === a.name)?.name ?? a.name} · ${wordOf(lookOf(a, now))} · ${lasted(a, now)}`}</State>
              {a.report && <p className="pl-5 text-xs break-words text-dim">{a.report}</p>}
            </div>
          ))}
        </Section>
      )}
      {needs.length > 0 && <Section name="Comes after">{list(needs)}</Section>}
      {next.length > 0 && <Section name={part.status === "completed" ? "Opened the way for" : "Holds back"}>{list(next)}</Section>}
    </Card>
  );
}

/** An agent that is not at work: what it is for, what it may do and what it did. */
export function MemberDetails({ m, reach, now }: { m: Member; /** The conversation can call it. */ reach: boolean; now: number }) {
  const { role } = m;
  if (!role) return null;
  const facts = [["model", role.model], ["can", role.can.join(", ")], ["time limit", `${role.minutes} min`], ["file", role.path]] as const;
  return (
    <Card icon={faceOf(m.id)} name={m.name} under={reach ? "ready" : wordOf(standing(m))}>
      <p className="mt-4">{role.description}</p>
      {!reach && WHY[role.standing] && <Note>{WHY[role.standing]}</Note>}
      <dl className="mt-4 grid grid-cols-[6rem_1fr] gap-y-1.5 border-y border-line py-3">
        {facts.map(([name, value]) => (
          <div key={name} className="contents">
            <dt className="text-dim">{name}</dt>
            <dd className="min-w-0 break-words">{value}</dd>
          </div>
        ))}
      </dl>
      <Section name="Last tasks">
        {m.past.length ? (
          <ol className="space-y-2">
            {m.past.slice(0, 20).map((a) => (
              <li key={`${a.id}${a.startedAt}`}>
                <State look={lookOf(a, now)}>{a.task}</State>
                <span className="block pl-5 text-xs text-dim">
                  {new Date(a.startedAt).toLocaleDateString("en-GB")} {clock(a.startedAt)} · {lasted(a, now)}
                </span>
              </li>
            ))}
          </ol>
        ) : (
          <p className="text-dim">None yet.</p>
        )}
      </Section>
    </Card>
  );
}
