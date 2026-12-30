import type { ReactNode } from "react";
import { type Execution, failed, isLive, type Look, lookOf, type Member, type Part, reasonOf, type Role, sayOf, type Seen, seenPart, standing } from "@/lib/agentops";
import { compact, elapsed } from "@/lib/format";
import { Icon } from "../icons";

const LOOK: Record<Look, readonly [Parameters<typeof Icon>[0]["name"], string, string]> = {
  running: ["loading", "animate-spin text-blue motion-reduce:animate-none", "running"],
  pending: ["minus", "text-dim", "pending"],
  blocked: ["minus", "text-yellow", "blocked"],
  timeout: ["close", "text-red", "out of time"],
  waiting: ["minus", "text-yellow", "waiting"],
  quiet: ["warning", "text-yellow", "quiet"],
  ok: ["done", "text-green", "completed"],
  idle: ["minus", "text-dim", "idle"],
  off: ["minus", "text-dim", "off"],
  deepseek: ["minus", "text-dim", "in DeepSeek chats"],
  unconnected: ["warning", "text-dim", "cannot run"],
  error: ["close", "text-red", "failed"],
  stopped: ["minus", "text-dim", "stopped"],
  lost: ["warning", "text-dim", "not followed"],
};
export const wordOf = (look: Look) => LOOK[look][2];
export const EDGE: Record<Look, string> = { pending: "border-line", blocked: "border-line", timeout: "border-red", running: "border-blue", waiting: "border-yellow", quiet: "border-yellow", ok: "border-green", idle: "border-line", off: "border-line", deepseek: "border-line", unconnected: "border-line", error: "border-red", stopped: "border-line", lost: "border-line" };

export function State({ look, children }: { look: Look; children?: ReactNode }) {
  const [icon, color, word] = LOOK[look];
  return (
    <span className="inline-flex max-w-full min-w-0 items-center gap-1.5">
      <Icon name={icon} className={`size-3.5 shrink-0 ${color}`} />
      <span className="truncate">{children ?? word}</span>
    </span>
  );
}

export function stateText(a: Execution, now: number): string {
  return sayOf(a, now) ?? wordOf(lookOf(a, now));
}
/** Not known for one that is not followed: it has a beginning and no end. */
export const lasted = (a: Execution, now: number) => (a.status === "lost" || (!a.endedAt && !now) ? "–" : elapsed((a.endedAt ?? now) - a.startedAt));
export const clock = (at: number) => new Date(at).toLocaleTimeString("en-GB");

export const Note = ({ children }: { children: ReactNode }) => <span className="mt-2 block border-l-2 border-yellow pl-2.5 break-words">{children}</span>;
/** Who does a part, and on which model. */
export function under(part: Part, members: Member[]): string {
  const last = part.agents.at(-1);
  const id = last?.name ?? part.owner;
  const m = members.find((x) => x.id === id);
  return [m?.name ?? id ?? "nobody yet", last ? (last.model ?? last.provider) : m?.role?.model].filter(Boolean).join(" · ");
}

const Row = ({ name, children }: { name: string; children: ReactNode }) => (
  <>
    <dt className="text-dim">{name}</dt>
    <dd className="min-w-0 break-words">{children}</dd>
  </>
);

/** Why one that is not off may not work. */
export const WHY: Partial<Record<Role["standing"], string>> = {
  deepseek: "It works when the conversation is with DeepSeek: there every agent uses the model of the conversation, and is paid per use. In a conversation with Claude it is not offered.",
  unconnected: "No agent runs on this model. Choose one of Claude or of DeepSeek.",
};
export const SIDE = "w-[380px] shrink-0 overflow-y-auto border-l border-line bg-panel p-5 text-[13px]";

/** All that is known of what an agent did. */
export function Details({ a, seen, now, onStop }: { a: Execution; /** When more is known than its events say. */ seen?: Seen; now: number; /** None: it cannot be stopped alone. */ onStop?: () => void }) {
  const look = seen?.look ?? lookOf(a, now);
  return (
    <aside aria-label={a.name} className={SIDE}>
      <h2 className="flex items-center gap-3 text-[15px] font-bold text-white">
        <span className="truncate">{a.name}</span>
        <span className="text-[13px] font-normal text-text">
          <State look={look}>{seen ? seen.text : stateText(a, now)}</State>
        </span>
        {onStop && isLive(a) && (
          <button onClick={onStop} title="Ends this agent. The conversation and the others go on" className="ml-auto rounded-lg border border-line px-3 py-1 text-xs font-normal text-red hover:bg-selected">
            Stop
          </button>
        )}
      </h2>
      <dl className="mt-4 grid grid-cols-[7.5rem_1fr] gap-y-1.5">
        <Row name="task">{a.task || "–"}</Row>
        <Row name="provider">{a.provider}</Row>
        <Row name="model">{a.model ?? <span className="text-dim">not reported</span>}</Row>
        <Row name="started">{clock(a.startedAt)}</Row>
        <Row name="duration">{lasted(a, now)}</Row>
        <Row name="last activity">{clock(a.lastAt)}</Row>
        <Row name="attempt">{a.attempts}</Row>
        <Row name="actions">{a.actions || <span className="text-dim">not reported</span>}</Row>
        <Row name="tokens">{a.tokens === undefined ? <span className="text-dim">not reported</span> : compact(a.tokens)}</Row>
      </dl>
      {a.report && (
        <>
          <h3 className="mt-5 font-bold text-white">{failed(a) ? "Error" : "Report"}</h3>
          <p className={`mt-1 break-words ${failed(a) ? "text-red" : ""}`}>{a.report}</p>
        </>
      )}
      <h3 className="mt-5 font-bold text-white">Actions</h3>
      {a.log.length ? (
        <ol className="mt-1 space-y-1">
          {a.log.slice(-50).toReversed().map((l, i) => (
            <li key={a.log.length - i} className="flex gap-3">
              <time className="shrink-0 text-dim tabular-nums">{clock(l.at)}</time>
              <span className="min-w-0 break-words">{l.text}</span>
            </li>
          ))}
        </ol>
      ) : (
        <p className="mt-1 text-dim">None reported.</p>
      )}
    </aside>
  );
}

/** An agent that is not working: what it is for, what it may do and what it did. */
export function MemberDetails({ m, now }: { m: Member; now: number }) {
  const { role } = m;
  return (
    <aside aria-label={m.name} className={SIDE}>
      <h2 className="flex items-center gap-3 text-[15px] font-bold text-white">
        <span className="truncate">{m.name}</span>
        <span className="text-[13px] font-normal text-text">
          <State look={standing(m)} />
        </span>
      </h2>
      {role ? (
        <>
          <p className="mt-3">{role.description}</p>
          {WHY[role.standing] && <p className="mt-3 border-l-2 border-yellow pl-2.5">{WHY[role.standing]}</p>}
          <dl className="mt-4 grid grid-cols-[7.5rem_1fr] gap-y-1.5">
            <Row name="called">{role.id}</Row>
            <Row name="model">{role.model}</Row>
            <Row name="can">{role.can.join(", ")}</Row>
            <Row name="time limit">{role.minutes} min</Row>
            <Row name="file">{role.path}</Row>
          </dl>
          <p className="mt-3 text-xs text-dim">Change it in Agents, or in the file. It applies from the next message.</p>
        </>
      ) : (
        <p className="mt-3 text-dim">Not a fixed agent of phx. It registered itself: Claude Code offers it, or it was seen working.</p>
      )}
      <h3 className="mt-5 font-bold text-white">Last tasks</h3>
      {m.past.length ? (
        <ol className="mt-1 space-y-2">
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
        <p className="mt-1 text-dim">None yet.</p>
      )}
    </aside>
  );
}

/** A task: what it waits for, and who worked on it. */
export function TaskDetails({ part, parts, active, members, now, onPick }: { part: Part; parts: Part[]; active: boolean; members: Member[]; now: number; onPick: (id: string) => void }) {
  const seen = seenPart(part, parts, active, now);
  const next = parts.filter((p) => part.number && p.needs.includes(part.number));
  const names = (of: Part[]) => (of.length ? of.map((p) => `#${p.number} ${p.title}`).join(", ") : "nothing");
  return (
    <aside aria-label={part.title} className={SIDE}>
      <h2 className="text-[15px] font-bold break-words text-white">
        #{part.number} {part.title}
      </h2>
      <p className="mt-2">
        <State look={seen.look}>{seen.text}</State>
      </p>
      {seen.look === "blocked" && <Note>{reasonOf(part, parts, active, now)}</Note>}
      {part.held && <Note>phx did not let an agent start: {part.held}</Note>}
      <dl className="mt-4 grid grid-cols-[7.5rem_1fr] gap-y-1.5">
        <Row name="who">{under(part, members)}</Row>
        <Row name="needs">{names(parts.filter((p) => p.number && part.needs.includes(p.number)))}</Row>
        <Row name="needed by">{names(next)}</Row>
      </dl>
      <h3 className="mt-5 font-bold text-white">Agents that worked on it</h3>
      {part.agents.length ? (
        <ol className="mt-1 space-y-2">
          {part.agents.map((a) => (
            <li key={a.id}>
              <button onClick={() => onPick(a.id)} className="max-w-full text-left hover:text-accent">
                <State look={lookOf(a, now)}>
                  {members.find((m) => m.id === a.name)?.name ?? a.name} · {stateText(a, now)} · {lasted(a, now)}
                </State>
              </button>
              {a.report && <p className="pl-5 break-words text-dim">{a.report}</p>}
            </li>
          ))}
        </ol>
      ) : (
        <p className="mt-1 text-dim">None yet.</p>
      )}
    </aside>
  );
}
