import "./now.css";
import { useId, useMemo } from "react";
import { type Execution, inReach, LEAD, lineOf, type Look, type Member, NODE, type Part, type Point, placeRun, type Run, type Seen, standing } from "@/lib/agentops";
import { Icon } from "../icons";
import { PanZoom } from "../pan-zoom";
import { faceOf, lasted, TONE, wordOf } from "./parts";

const MUTED = "#5b6377";
/** The light of each state: its ring, its icon and the end of the line that reaches it. */
const LIGHT: Record<Look, string> = {
  running: "var(--color-blue)",
  waiting: "var(--color-yellow)",
  quiet: "var(--color-yellow)",
  ok: "var(--color-green)",
  error: "var(--color-red)",
  timeout: "var(--color-red)",
  resumable: "var(--color-accent)",
  idle: "#8b93a3",
  pending: MUTED,
  blocked: MUTED,
  stopped: MUTED,
  lost: MUTED,
  off: MUTED,
  deepseek: MUTED,
  unconnected: MUTED,
};

/** The ring around a disk, apart from it. Its shape tells the state too: whole, turning, or cut where the work was. */
function Ring({ look, lead }: { look: Look; lead: boolean }) {
  const r = NODE.r + 2;
  const color = lead ? "var(--color-accent)" : LIGHT[look];
  const faint = !lead && color === MUTED;
  const arc = lead ? { strokeDasharray: "86 14", strokeDashoffset: -7, transform: "rotate(-90)" } : look === "running" || look === "resumable" ? { strokeDasharray: "57 43", transform: "rotate(-90)" } : undefined;
  return (
    <svg aria-hidden viewBox={`${-r - 4} ${-r - 4} ${r * 2 + 8} ${r * 2 + 8}`} className="pointer-events-none absolute -inset-1.5 size-[calc(100%+0.75rem)]" fill="none" stroke={color} strokeLinecap="round">
      {arc && !lead && <circle r={r} strokeWidth={1.5} opacity={0.18} />}
      <g className={look === "running" && !lead ? "agentops-turn" : undefined}>
        {look === "running" && !lead && <circle r={r} pathLength={100} strokeWidth={6} opacity={0.16} {...arc} />}
        <circle r={r} pathLength={100} strokeWidth={faint ? 1.25 : arc && !lead ? 2.25 : 1.75} opacity={faint ? 0.5 : lead ? 0.8 : 0.9} {...arc} />
      </g>
    </svg>
  );
}

interface Dot {
  id: string;
  icon: Parameters<typeof Icon>[0]["name"];
  title: string;
  under: string;
  line: string;
  look: Look;
  hint?: string;
  /** It waits for the user. */
  onAnswer?: () => void;
}

function Node({ dot, at, picked, onPick }: { dot: Dot; at: Point; picked: boolean; onPick: (id: string) => void }) {
  const { r } = NODE;
  const lead = dot.id === LEAD;
  return (
    <>
      <button onClick={() => onPick(dot.id)} aria-pressed={picked} title={dot.hint} className="group absolute flex items-center gap-3 text-left text-xs" style={{ left: at.x - r, top: at.y - r, height: r * 2, width: r * 2 + NODE.text }}>
        <span className={`relative grid shrink-0 place-items-center rounded-full p-1 ${picked ? "outline-1 outline-offset-[7px] outline-white/45" : ""}`} style={{ width: r * 2, height: r * 2 }}>
          <Ring look={dot.look} lead={lead} />
          <span className={`agentops-disk grid size-full place-items-center rounded-full ${lead ? "agentops-lead" : ""}`} style={{ color: lead ? "#ffb494" : `color-mix(in srgb, ${LIGHT[dot.look]} 80%, white)` }}>
            <Icon name={dot.icon} className={lead ? "size-7" : "size-6"} />
          </span>
        </span>
        <span className="min-w-0 flex-1 leading-[18px]">
          <b className="block truncate text-[13px] text-white group-hover:text-accent">{dot.title}</b>
          <span className="block truncate">{dot.under}</span>
          <span className={`block truncate ${TONE[dot.look]}`}>{dot.line}</span>
        </span>
      </button>
      {dot.onAnswer && (
        <button onClick={dot.onAnswer} className="absolute rounded-md bg-accent px-3 py-1 text-xs font-bold text-bg hover:brightness-110" style={{ left: at.x + r + 12, top: at.y + r }}>
          Answer in the chat
        </button>
      )}
    </>
  );
}

/** A line of light, from the color of where it leaves to that of what it reaches: thin and faint while it was not reached. */
function Thread({ id, d, a, b, from, to, resting }: { id: string; d: string; a: Point; b: Point; /** None: it leaves who coordinates. */ from?: Look; to: Look; /** Nothing was handed out: it only shows who is there. */ resting: boolean }) {
  const start = from ? LIGHT[from] : "var(--color-accent)";
  const end = LIGHT[to];
  const reached = !resting && end !== MUTED && to !== "idle";
  // It dies out before what was cut short.
  const cut = to === "resumable";
  const [near, far] = cut ? [0.8, 0] : reached ? [0.95, 0.95] : [0.55, 0.4];
  return (
    <g>
      <linearGradient id={id} gradientUnits="userSpaceOnUse" x1={a.x} y1={a.y} x2={b.x} y2={b.y}>
        <stop offset="0.1" stopColor={start} stopOpacity={near} />
        {cut && <stop offset="0.65" stopColor={end} stopOpacity={0.3} />}
        <stop offset="0.9" stopColor={end} stopOpacity={far} />
      </linearGradient>
      {reached && !cut && [11, 8, 5].map((w) => <path key={w} d={d} stroke={`url(#${id})`} strokeWidth={w} opacity={to === "running" ? 0.07 : 0.04} />)}
      <path d={d} stroke={`url(#${id})`} strokeWidth={to === "running" ? 2.2 : reached && !cut ? 1.7 : 1.2} />
      {to === "running" && (
        // A tail that gets brighter up to its head: each is shorter, and all end at the same point.
        <g stroke="#e6edff">
          {[16, 11, 7, 3].map((long) => (
            <path key={long} d={d} pathLength={100} className="agentops-spark" strokeDasharray={`0 ${16 - long} ${long} 94`} strokeWidth={2.6} opacity={0.36} />
          ))}
        </g>
      )}
    </g>
  );
}

/** Specks in the water. Always the same: they are not data. */
const SPECKS = Array.from({ length: 70 }, (_, i) => ({ x: (i * 24.83) % 100, y: (i * 41.7 + i * i * 0.13) % 100, r: 0.6 + (i % 3) * 0.35, o: 0.08 + (i % 4) * 0.05 }));

/** The header of the page, over the drawing: the light goes on behind it. */
const HEADER = 72;

interface Props {
  run?: Run;
  /** Who coordinates it. */
  leader?: Execution;
  parts: Part[];
  active: boolean;
  lead?: Seen;
  members: Member[];
  /** The conversation runs on DeepSeek. */
  deepseek: boolean;
  now: number;
  picked?: string;
  onPick: (id: string) => void;
  /** Goes to the conversation, while it is open. */
  onAnswer?: () => void;
  onModels: () => void;
  /** Room taken by the details. */
  right: number;
}
/** Who works on what, and what comes after what; before anything was handed out, who is there to work. */
export function Now({ run, leader, parts, active, lead, members, deepseek, now, picked, onPick, onAnswer, onModels, right }: Props) {
  const ids = useId();
  const team = parts.length ? [] : members.filter((m) => m.role);
  const near = team.filter((m) => inReach(m.role!, deepseek));
  const far = team.filter((m) => !near.includes(m));
  const dots: Dot[] = parts.length
    ? parts.map((p) => {
        const last = p.agents.at(-1);
        const id = last?.name ?? p.owner;
        const who = members.find((m) => m.id === id);
        const model = last ? (last.model ?? last.provider) : who?.role?.model;
        const { look, text } = lineOf(p, parts, active, now);
        return { id: p.id, icon: faceOf(id), title: `${p.number ? `#${p.number} ` : ""}${p.title}`, under: [who?.name ?? id ?? "nobody yet", model].filter(Boolean).join(" · "), line: text, look, hint: p.title, onAnswer: look === "waiting" ? onAnswer : undefined };
      })
    : near.map((m) => ({ id: `@${m.id}`, icon: faceOf(m.id), title: m.name, under: deepseek ? "the model of the chat" : m.role!.model, line: `can ${m.role!.can.join(", ")}`, look: "idle", hint: m.role!.description }));

  const shape = JSON.stringify(parts.length ? parts.map((p) => p.needs.flatMap((n) => parts.findIndex((x) => x.number === n)).filter((n) => n >= 0)) : near.map(() => []));
  const { top, nodes, edges, steps, ...size } = useMemo(() => placeRun(JSON.parse(shape) as number[][]), [shape]);
  const rest = useMemo(() => placeRun(Array.from({ length: far.length }, () => [])), [far.length]);
  const width = Math.max(size.width, far.length ? rest.width : 0);
  // Those out of reach go below a line, without the one that coordinates.
  const line = size.height + 24;
  const fy = far.length ? line + 100 - rest.nodes[0]!.y : 0;
  const height = far.length ? fy + rest.height : size.height;
  const shift = (w: number) => (width - w) / 2;
  const [dx, fx] = [shift(size.width), shift(rest.width)];
  const move = (p: Point, x: number, y = 0): Point => ({ x: p.x + x, y: p.y + y });

  const tasks = parts.filter((p) => p.number).length;
  const orchestrator: Dot = {
    id: LEAD,
    icon: "lead",
    title: "Orchestrator",
    under: tasks ? `split it in ${tasks} task${tasks === 1 ? "" : "s"}` : (run?.lead.log.at(-1)?.text ?? "the conversation itself"),
    line: leader && lead ? `${lead.text ?? wordOf(lead.look)} · ${lasted(leader, now)}` : "uses the model of the chat",
    look: lead?.look ?? "idle",
    hint: run?.title,
    onAnswer: lead?.text === "waiting for you" && !dots.some((d) => d.onAnswer) ? onAnswer : undefined,
  };
  return (
    <div className="absolute inset-0">
      <svg aria-hidden className="pointer-events-none absolute inset-0 size-full">
        {SPECKS.map((s, i) => (
          <circle key={i} cx={`${s.x}%`} cy={`${s.y}%`} r={s.r} fill="#aeb8d6" opacity={s.o} />
        ))}
      </svg>
      <PanZoom key={`${run?.id} ${dots.length}`} plain width={width} height={height} top={HEADER} bottom={52} right={right} label="Who works on what">
        <div aria-hidden className="agentops-light pointer-events-none absolute h-[680px] w-[1100px] -translate-1/2" style={{ left: top.x + dx, top: top.y }} />
        <svg aria-hidden width={width} height={size.height} className="pointer-events-none absolute inset-0 overflow-visible">
          <g transform={`translate(${dx})`} fill="none">
            {edges.map((e) => (
              <Thread key={`${e.from} ${e.to}`} id={`${ids}${e.from ?? "lead"}-${e.to}`} d={e.d} a={e.from === undefined ? top : nodes[e.from]!} b={nodes[e.to]!} from={e.from === undefined ? undefined : dots[e.from]!.look} to={dots[e.to]!.look} resting={!parts.length} />
            ))}
          </g>
        </svg>
        {steps.map((s, i) => (
          <span key={i} className="absolute left-0 -translate-y-1/2 text-xs text-dim" style={{ top: s.y }}>
            {s.word}
          </span>
        ))}
        <Node dot={orchestrator} at={move(top, dx)} picked={picked === LEAD} onPick={onPick} />
        {dots.map((d, i) => (
          <Node key={d.id} dot={d} at={move(nodes[i]!, dx)} picked={d.id === picked} onPick={onPick} />
        ))}
        {far.length > 0 && (
          <div className="absolute inset-x-0 flex items-center gap-4 border-t border-line pt-3 text-xs text-dim" style={{ top: line }}>
            <span>{deepseek ? "Out of reach: off, or on a model no agent runs on" : far.every((m) => standing(m) === "deepseek") ? "Out of reach: they only work when the chat is with DeepSeek" : "Out of reach of this conversation"}</span>
            <button onClick={onModels} className="ml-auto rounded-lg border border-line px-3 py-1 text-text hover:bg-selected">
              Change models
            </button>
          </div>
        )}
        {far.map((m, i) => (
          <Node key={m.id} dot={{ id: `@${m.id}`, icon: faceOf(m.id), title: m.name, under: m.role!.model, line: wordOf(standing(m)), look: standing(m), hint: m.role!.description }} at={move(rest.nodes[i]!, fx, fy)} picked={picked === `@${m.id}`} onPick={onPick} />
        ))}
      </PanZoom>
    </div>
  );
}
