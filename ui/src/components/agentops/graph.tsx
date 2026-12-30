import { useMemo } from "react";
import { BOX, LEAD, type Look, type Member, type Part, partsOf, placeRun, type Run, type Seen, seenPart, standing } from "@/lib/agentops";
import { PanZoom } from "../security/pan-zoom";
import { EDGE, State, under } from "./parts";

const CARD = "absolute flex flex-col justify-between rounded-box border px-3.5 py-2.5 text-left text-[13px]";

interface Box {
  id: string;
  title: string;
  under: string;
  look: Look;
  text?: string;
  hint?: string;
}

/** The parts of the request; while there is none, the team that may take them. */
function boxesOf(parts: Part[], active: boolean, members: Member[], now: number): Box[] {
  if (parts.length) {
    return parts.map((p) => {
      const { look, text } = seenPart(p, parts, active, now);
      return { id: p.id, title: `${p.number ? `#${p.number} ` : ""}${p.title}`, under: under(p, members), look, text, hint: p.title };
    });
  }
  return members.flatMap((m) => (m.role ? { id: `@${m.id}`, title: m.name, under: `${m.role.can.join(", ")} · ${m.role.model}`, look: standing(m), hint: m.role.description } : []));
}

interface Props {
  active: boolean;
  run?: Run;
  lead?: Seen;
  members: Member[];
  now: number;
  picked?: string;
  onPick: (id: string) => void;
}
/** Who handed work to whom, or who is there to take it. */
export function RunGraph({ run, active, lead, members, now, picked, onPick }: Props) {
  const parts = useMemo(() => (run ? partsOf(run) : []), [run]);
  const below = boxesOf(parts, active, members, now);
  const needs = below.map((_, i) => parts[i]?.needs.flatMap((n) => parts.findIndex((p) => p.number === n)).filter((n) => n >= 0) ?? []);
  const shape = JSON.stringify(needs);
  const { top, boxes, lines, arrows, width, height } = useMemo(() => placeRun(JSON.parse(shape) as number[][]), [shape]);
  const all: [Box, { x: number; y: number }][] = [
    [{ id: LEAD, title: "Orchestrator", under: `coordinates · ${run?.lead.model ?? "model of the chat"}`, look: lead?.look ?? "idle", text: lead?.text, hint: run?.title }, top],
    ...below.map((b, i): [Box, { x: number; y: number }] => [b, boxes[i]!]),
  ];
  return (
    <div className="relative min-w-0 flex-1">
      <PanZoom key={`${run?.id} ${below.length}`} plain width={width} height={height} bottom={28} label="Who handed work to whom">
        <svg aria-hidden width={width} height={height} className="pointer-events-none absolute inset-0 overflow-visible">
          {lines.map((d, i) => (
            <path key={i} d={d} fill="none" stroke="var(--color-dim)" strokeDasharray="4 5" strokeOpacity={parts.length ? 0.7 : 0.35} />
          ))}
          <marker id="needs" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto">
            <path d="M0 0L8 4L0 8Z" fill="var(--color-accent)" />
          </marker>
          {arrows.map((d) => (
            <path key={d} d={d} fill="none" stroke="var(--color-accent)" strokeWidth={1.5} markerEnd="url(#needs)" />
          ))}
        </svg>
        {all.map(([b, at]) => (
          <button key={b.id} onClick={() => onPick(b.id)} aria-pressed={b.id === picked} title={b.hint} className={`${CARD} hover:bg-selected ${b.id === picked ? "bg-selected" : "bg-panel"} ${EDGE[b.look]}`} style={{ left: at.x, top: at.y, width: BOX.w, height: BOX.h }}>
            <b className="max-w-full truncate text-white">{b.title}</b>
            <span className="max-w-full truncate text-dim">{b.under}</span>
            <State look={b.look}>{b.text}</State>
          </button>
        ))}
      </PanZoom>
    </div>
  );
}
