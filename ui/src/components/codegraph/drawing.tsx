import { memo, useMemo } from "react";
import { baseName, type CodeFile, type Edge, type Index, lineOf, PILL, place, placeImpact, type Reached, type Role, type Scope } from "@/lib/codegraph";
import { PanZoom } from "../security/pan-zoom";

export const ROLE_COLOR: Record<Role, string> = { module: "var(--color-blue)", component: "var(--color-purple)", test: "var(--color-green)" };
/** The same as on the sides: the zoom buttons float over the corner. */
const BELOW = 28;

interface PillProps {
  file: CodeFile;
  x: number;
  y: number;
  look: "picked" | "used" | "uses" | "near" | "far";
  cycle: boolean;
  count?: number;
  onPick: () => void;
}
const LOOK = {
  picked: "border-2 border-accent bg-[#3a2a26] font-bold text-white",
  used: "border-[#a5604a] bg-selected text-white",
  uses: "border-teal bg-selected text-white",
  near: "border-line bg-raised text-text",
  far: "border-line bg-raised text-text opacity-50 hover:opacity-100",
};
function Pill({ file, x, y, look, cycle, count, onPick }: PillProps) {
  return (
    <button onClick={onPick} aria-pressed={look === "picked"} title={file.path} className={`absolute flex items-center gap-1.5 rounded-[5px] border px-[7px] text-left text-[11.5px] leading-none ${LOOK[look]}`} style={{ left: x, top: y, width: PILL.w, height: PILL.h }}>
      <span className="size-[7px] shrink-0 rounded-full" style={{ background: look === "picked" ? "var(--color-accent)" : ROLE_COLOR[file.role] }} />
      <span className="min-w-0 flex-1 truncate py-0.5">{baseName(file.path)}</span>
      {cycle ? (
        <span aria-label="in a cycle" className="text-red">
          ↻
        </span>
      ) : (
        !!count && <span className="text-[10px] font-normal text-dim">{count}</span>
      )}
    </button>
  );
}

const Lines = memo(function Lines({ paths, color, strong }: { paths: { d: string; types: boolean }[]; color: string; strong?: boolean }) {
  return paths.map(({ d, types }, i) => <path key={i} d={d} fill="none" stroke={color} strokeOpacity={strong ? 0.85 : 0.55} strokeWidth={strong ? 1.5 : 1} strokeDasharray={types ? "4 3" : undefined} />);
});

interface GraphProps {
  index: Index;
  scope: Scope;
  files: number[];
  edges: Edge[];
  picked?: number;
  onPick: (file: number) => void;
}
/** The folders and their files. The imports of the picked file are stronger; all pass behind the boxes, so the names stay readable. */
export function GraphDrawing({ index, scope, files, edges, picked, onPick }: GraphProps) {
  const used = (i: number) => scope.usedBy.get(i)?.length ?? 0;
  const placed = useMemo(() => place(index, files, edges, (i) => scope.usedBy.get(i)?.length ?? 0, scope.whole), [index, scope, files, edges]);
  const paths = useMemo(() => {
    const of = (some: Edge[]) => some.flatMap((e) => { const d = lineOf(placed, e.from, e.to); return d ? [{ d, types: e.type_only }] : []; });
    const rest = edges.filter((e) => e.to !== picked && e.from !== picked);
    // Each in the color of the file it leaves from, the same as its dot.
    const others = (Object.keys(ROLE_COLOR) as Role[]).map((role) => ({ role, lines: of(rest.filter((e) => index.files[e.from]!.role === role)) }));
    return { others, used: of(edges.filter((e) => e.to === picked)), uses: of(edges.filter((e) => e.from === picked)) };
  }, [index, placed, edges, picked]);
  const near = useMemo(() => {
    const look = new Map<number, PillProps["look"]>();
    for (const e of edges) if (e.to === picked) look.set(e.from, "used");
    for (const e of edges) if (e.from === picked) look.set(e.to, "uses");
    if (picked !== undefined) look.set(picked, "picked");
    return look;
  }, [edges, picked]);
  return (
    <PanZoom plain width={placed.width} height={placed.height} bottom={BELOW} label="Graph of the imports">
      <svg aria-hidden width={placed.width} height={placed.height} className="pointer-events-none absolute inset-0 overflow-visible">
        {paths.others.map(({ role, lines }) => <Lines key={role} paths={lines} color={ROLE_COLOR[role]} />)}
        <Lines paths={paths.used} color="var(--color-accent)" strong />
        <Lines paths={paths.uses} color="var(--color-teal)" strong />
      </svg>
      {placed.boxes.map((b) => (
        <div key={b.name} className="absolute rounded-lg border border-line bg-panel" style={{ left: b.x, top: b.y, width: PILL.w + 18, height: b.h }}>
          <p className="flex justify-between gap-2 px-2 pt-1.5 text-[11px] leading-4 text-dim">
            <b className="truncate" title={b.name}>{b.name}</b>
            <span>{b.count}</span>
          </p>
        </div>
      ))}
      {files.map((i) => {
        const at = placed.at.get(i);
        return at && <Pill key={i} file={index.files[i]!} x={at.x} y={at.y} look={near.get(i) ?? (picked === undefined ? "near" : "far")} cycle={scope.inCycle.has(i)} count={used(i)} onPick={() => onPick(i)} />;
      })}
    </PanZoom>
  );
}

const STEP = ["Changed", "Direct dependents"];
const STEP_COLOR = ["var(--color-white)", "var(--color-accent)"];
/** What a change in the picked file may reach, step by step. When nobody imports it, what it uses. */
export function ImpactDrawing({ index, scope, picked, reached, onPick }: { index: Index; scope: Scope; picked: number; reached: Reached[]; onPick: (file: number) => void }) {
  const alone = !reached.length;
  const shown = useMemo(() => (reached.length ? reached : (scope.uses.get(picked) ?? []).map((e): Reached => ({ file: e.to, steps: 1, via: picked, line: e.line }))), [scope, picked, reached]);
  const { steps, at, width, height } = useMemo(() => placeImpact(index, picked, shown), [index, picked, shown]);
  const drawing = (
    <PanZoom key={picked} plain width={width} height={height} bottom={BELOW} label="What a change reaches">
      {steps.map((files, s) => (
        <p key={s} className="absolute top-0 flex justify-between border-b-2 pb-1.5 text-xs text-dim" style={{ left: at.get(files[0]!)!.x, width: PILL.w, borderColor: alone && s ? "var(--color-teal)" : STEP_COLOR[s] ?? "var(--color-yellow)" }}>
          <b className="text-white">{alone && s ? "It uses" : STEP[s] ?? `Transitive · ${s} steps`}</b>
          {files.length}
        </p>
      ))}
      <svg aria-hidden width={width} height={height} className="pointer-events-none absolute inset-0 overflow-visible">
        {shown.map((r) => {
          const [a, z] = [at.get(r.via)!, at.get(r.file)!];
          const [x1, x2, y1, y2] = [a.x + PILL.w, z.x, a.y + PILL.h / 2, z.y + PILL.h / 2];
          const middle = (x1 + x2) / 2;
          return <path key={r.file} d={`M${x1} ${y1}C${middle} ${y1} ${middle} ${y2} ${x2} ${y2}`} fill="none" stroke={alone ? "var(--color-teal)" : r.steps === 1 ? "var(--color-accent)" : "var(--color-yellow)"} strokeOpacity={r.steps === 1 ? 0.7 : 0.4} />;
        })}
      </svg>
      {[...at].map(([i, p]) => (
        <Pill key={i} file={index.files[i]!} x={p.x} y={p.y} look={i === picked ? "picked" : "near"} cycle={scope.inCycle.has(i)} onPick={() => onPick(i)} />
      ))}
    </PanZoom>
  );
  if (!alone) return drawing;
  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <div role="note" className="border-b border-line bg-panel px-5 py-3 text-[13px]">
        <p className="font-bold text-yellow">No file imports {baseName(index.files[picked]!.path)}. That does not mean nothing runs it.</p>
        <p className="mt-1 text-dim">It may be started by its path, by a scheduler, as a route or as the entry of the program. The code does not say it in an import, so it is not checked here.</p>
      </div>
      <div className="relative min-h-0 flex-1">{drawing}</div>
    </div>
  );
}
