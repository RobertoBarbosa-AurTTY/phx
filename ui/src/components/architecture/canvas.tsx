import { iconImage } from "@/lib/api";
import { type PointerEvent, type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { type Architecture, CARD, type Card, KINDS, type Kind, type Tone, addLink, type Line, brief, change, drawLines, logoOf, looseLine, moveLink, placeBox, snap, toneOf, wrongBox } from "@/lib/architecture";
import { Icon } from "../icons";

export const KIND_ICON = { web: "globe", api: "server", worker: "cog", database: "database", queue: "queue", cache: "cache", storage: "disk", service: "cloud", frontend: "window", mobile: "mobile", gateway: "gateway", balancer: "balance", cdn: "network", auth: "shield", realtime: "radio", search: "search", scheduler: "clock", email: "mail", observability: "activity", analytics: "chart", secrets: "key", llm: "sparkles", vectordb: "vectors" } as const satisfies Record<Kind, string>;

export const TONE: Record<Tone, string> = { blue: "bg-blue/12 text-blue", green: "bg-green/12 text-green", yellow: "bg-yellow/12 text-yellow", purple: "bg-purple/12 text-purple", teal: "bg-teal/12 text-teal" };
/** What floats over the drawing. */
export const FLOAT = "rounded-2xl border border-line bg-panel shadow-2xl shadow-black/50";
/** Room the floating boxes take from the drawing. */
const TOP = 104;
const BOTTOM = 96;
const SIDE = 24;

interface View {
  x: number;
  y: number;
  k: number;
}
/** A link being drawn, or one whose end is being taken to another card. `fixed`: the card that stays. */
interface Wire {
  fixed: string;
  x: number;
  y: number;
  moving?: { link: Line; end: "from" | "to" };
}
/** How near a card a link must be let go. */
const NEAR = 24;
const idOf = (l: { from: string; to: string }) => `${l.from}>${l.to}`;
interface Props {
  doc: Architecture;
  selected?: string;
  /** How many things are left to decide in each card and place. */
  left: Map<string, number>;
  /** Width covered by the panel on the right. */
  covered: number;
  onSelect: (id?: string) => void;
  onChange: (doc: Architecture, tag?: string) => void;
  /** Tells where the middle of what is seen is: new cards go there. */
  middle: { current: () => { x: number; y: number } };
  /** What floats over it; it gets the zoom button. */
  children: (zoom: ReactNode) => ReactNode;
}

/** Where the cards are moved and linked. The background moves the view; the wheel zooms. */
export function Canvas({ doc, selected, left, covered, onSelect, onChange, middle, children }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View>({ x: 0, y: 0, k: 1 });
  const [drag, setDrag] = useState<{ id: string; x: number; y: number }>();
  const [wire, setWire] = useState<Wire>();
  /** The link that was clicked. */
  const [link, setLink] = useState<string>();
  /** Where the pointer went down, and what was there. */
  const start = useRef<{ px: number; py: number; x: number; y: number; moved: boolean }>(undefined);

  const world = useCallback(
    (px: number, py: number) => {
      const r = box.current!.getBoundingClientRect();
      return { x: (px - r.left - view.x) / view.k, y: (py - r.top - view.y) / view.k };
    },
    [view],
  );
  const fit = useCallback(() => {
    const r = box.current?.getBoundingClientRect();
    if (!r) return;
    if (!doc.cards.length) return setView({ x: r.width / 2, y: r.height / 2, k: 1 });
    const [width, height] = [Math.max(200, r.width - covered - SIDE * 2), Math.max(200, r.height - TOP - BOTTOM)];
    const xs = doc.cards.map((c) => c.x);
    const ys = doc.cards.map((c) => c.y);
    const [x, y] = [Math.min(...xs) - 30, Math.min(...ys) - 54];
    const [w, h] = [Math.max(...xs) + CARD.w + 30 - x, Math.max(...ys) + CARD.h + 30 - y];
    const k = Math.max(0.25, Math.min(1.25, width / w, height / h));
    setView({ k, x: SIDE + (width - w * k) / 2 - x * k, y: TOP + (height - h * k) / 2 - y * k });
  }, [doc.cards, covered]);
  // Once, when it opens: after that the view is the user's.
  useLayoutEffect(fit, []);
  // The panel that opens must not hide the card it is about, nor the drawing while there is room for it on the left.
  useEffect(() => {
    const card = doc.cards.find((c) => c.id === selected);
    if (!doc.cards.length || !covered) return;
    setLink(undefined);
    const xs = doc.cards.map((c) => c.x);
    setView((v) => {
      const over = (x: number) => (x + CARD.w) * v.k + v.x - (box.current!.clientWidth - covered - SIDE);
      const room = Math.min(...xs) * v.k + v.x - SIDE * 2;
      const by = Math.max(card ? over(card.x) : 0, Math.min(over(Math.max(...xs)), room));
      const [top, bottom] = card ? [card.y * v.k + v.y - TOP, (card.y + CARD.h) * v.k + v.y - (box.current!.clientHeight - BOTTOM)] : [0, 0];
      return { ...v, x: v.x - Math.max(0, by), y: v.y - (bottom > 0 ? bottom : Math.min(0, top)) };
    });
  }, [selected, covered]);
  useEffect(() => {
    middle.current = () => {
      const r = box.current!.getBoundingClientRect();
      const at = world(r.left + (r.width - covered) / 2, r.top + r.height / 2);
      return { x: at.x - CARD.w / 2, y: at.y - CARD.h / 2 };
    };
  }, [middle, world, covered]);
  // React listens to the wheel without being able to stop the page's zoom.
  useEffect(() => {
    const el = box.current!;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const [px, py] = [e.clientX - r.left, e.clientY - r.top];
      setView((v) => {
        const k = Math.min(2, Math.max(0.25, v.k * Math.exp(-e.deltaY / 600)));
        return { k, x: px - ((px - v.x) * k) / v.k, y: py - ((py - v.y) * k) / v.k };
      });
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  const down = (e: PointerEvent<Element>, x: number, y: number) => {
    e.stopPropagation();
    if (e.button) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    start.current = { px: e.clientX, py: e.clientY, x, y, moved: false };
  };
  /** How far the pointer went since it was down; undefined while it did not really move. */
  const moved = (e: PointerEvent<Element>) => {
    const s = start.current;
    if (!s) return undefined;
    const [dx, dy] = [e.clientX - s.px, e.clientY - s.py];
    if (!s.moved && Math.hypot(dx, dy) < 5) return undefined;
    s.moved = true;
    return { s, dx, dy };
  };
  const end = () => {
    start.current = undefined;
    setDrag(undefined);
    setWire(undefined);
  };

  const cards = drag ? doc.cards.map((c) => (c.id === drag.id ? { ...c, x: drag.x, y: drag.y } : c)) : doc.cards;
  const byId = new Map(cards.map((c) => [c.id, c]));
  const over = wire && cards.find((c) => c.id !== wire.fixed && wire.x >= c.x - NEAR && wire.x <= c.x + CARD.w + NEAR && wire.y >= c.y - NEAR && wire.y <= c.y + CARD.h + NEAR);
  const dots = 20 * view.k;
  const lines = drawLines(cards, doc.links);
  const chosen = lines.find((l) => idOf(l) === link);
  const isLit = (l: Line) => (chosen ? l === chosen : selected === l.from || selected === l.to);
  const stored = (l: Line) => doc.links.find((x) => idOf(x) === idOf(l))!;
  const dropWire = () => {
    if (wire && over) {
      const { moving } = wire;
      const to = moving ? moveLink(doc, stored(moving.link), moving.end, over.id) : addLink(doc, wire.fixed, over.id);
      if (to !== doc) onChange(to);
      if (moving) setLink(undefined);
    }
    end();
  };
  const cut = (l: Line) => {
    onChange({ ...doc, links: doc.links.filter((x) => idOf(x) !== idOf(l)) });
    setLink(undefined);
  };
  useEffect(() => {
    if (!chosen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof Element && e.target.closest("input, textarea, select, [contenteditable=true]") && e.key !== "Escape") return;
      if (e.key === "Delete" || e.key === "Backspace") cut(chosen);
      else if (e.key === "Escape") setLink(undefined);
      else return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });
  return (
    <div className="relative min-h-0 flex-1 overflow-hidden">
    <div
      ref={box}
      role="group"
      aria-label={`The parts of ${doc.name}`}
      className="absolute inset-0 cursor-grab touch-none overflow-hidden select-none active:cursor-grabbing"
      style={{ backgroundImage: "radial-gradient(var(--color-line) 1px, transparent 1px)", backgroundSize: `${dots}px ${dots}px`, backgroundPosition: `${view.x}px ${view.y}px` }}
      onPointerDown={(e) => down(e, view.x, view.y)}
      onPointerMove={(e) => {
        if (e.target !== e.currentTarget) return; // a card or a link is what moves
        const m = moved(e);
        if (m) setView((v) => ({ ...v, x: m.s.x + m.dx, y: m.s.y + m.dy }));
      }}
      onPointerUp={() => {
        if (start.current && !start.current.moved) (setLink(undefined), onSelect(undefined));
        end();
      }}
      onPointerCancel={end}
    >
      <div className="absolute top-0 left-0 origin-top-left" style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.k})` }}>
        {doc.places.map((p) => {
          const b = placeBox(p.id, cards);
          return (
            b && (
              <div key={p.id} className={`absolute rounded-3xl border bg-white/[0.025] ${selected === p.id ? "border-accent" : "border-white/10"}`} style={{ left: b.x, top: b.y, width: b.w, height: b.h }}>
                <button onPointerDown={(e) => e.stopPropagation()} onClick={() => onSelect(p.id)} aria-pressed={selected === p.id} className="flex max-w-full items-center gap-2 rounded px-4 py-2.5 text-xs text-dim hover:text-white">
                  <Icon name="server" className="size-3.5" /> <b className="truncate font-semibold text-text">{p.name}</b>
                  <span className="truncate">{[p.spec.containers, p.spec.hosting].filter(Boolean).join(" · ")}</span>
                  <Left count={left.get(p.id)} />
                </button>
              </div>
            )
          );
        })}
        <svg className="pointer-events-none absolute overflow-visible" width={1} height={1} aria-hidden>
          <defs>
            {/* One for each color: WebKit does not know context-stroke, and paints it black. */}
            {([["link", "var(--color-dim)"], ["link-lit", "var(--color-accent)"]] as const).map(([id, color]) => (
              <marker key={id} id={id} viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="7" markerHeight="7" orient="auto">
                <path d="M1.5 1.5L8.5 5L1.5 8.5" fill="none" stroke={color} strokeWidth={1.6} strokeLinecap="round" strokeLinejoin="round" />
              </marker>
            ))}
          </defs>
          {lines.map((l) => (
            <g key={idOf(l)} opacity={wire?.moving && idOf(wire.moving.link) === idOf(l) ? 0.2 : 1} className="group/link">
              <path d={l.d} fill="none" strokeWidth={isLit(l) ? 2.2 : 1.8} stroke={isLit(l) ? "var(--color-accent)" : "var(--color-dim)"} strokeOpacity={isLit(l) ? 1 : 0.75} strokeLinecap="round" markerEnd={`url(#${isLit(l) ? "link-lit" : "link"})`} className="group-hover/link:stroke-accent" />
              {/* A thin line is hard to click: this one is not seen. */}
              <path d={l.d} fill="none" stroke="transparent" strokeWidth={18} style={{ pointerEvents: "stroke" }} className="cursor-pointer" onPointerDown={(e) => e.stopPropagation()} onClick={() => (onSelect(undefined), setLink(idOf(l)))} />
            </g>
          ))}
          {wire && <path d={over ? drawLines(cards, [wire.moving?.end === "from" ? { from: over.id, to: wire.fixed, label: "" } : { from: wire.fixed, to: over.id, label: "" }])[0]!.d : looseLine(byId.get(wire.fixed)!, wire, wire.moving?.end === "from")} fill="none" stroke="var(--color-accent)" strokeWidth={2.2} strokeLinecap="round" strokeDasharray={over ? undefined : "2 7"} markerEnd="url(#link-lit)" />}
        </svg>
        {lines.map(
          (l) =>
            l.label &&
            l !== chosen && (
              <span key={idOf(l)} className={`pointer-events-none absolute -translate-1/2 rounded-full border bg-bg px-2 py-px text-[0.7rem] whitespace-nowrap ${isLit(l) ? "border-accent/40 text-accent" : "border-line text-dim"}`} style={{ left: l.x, top: l.y }}>
                {l.label}
              </span>
            ),
        )}
        {cards.map((c) => {
          const wrong = wrongBox(c, { cards, places: doc.places });
          return (
          <div key={c.id} className="group absolute" style={{ left: c.x, top: c.y, width: CARD.w, height: CARD.h }}>
            <div
              role="button"
              tabIndex={0}
              aria-pressed={selected === c.id}
              aria-label={`${c.name}, ${KINDS[c.kind].label}`}
              className={`flex h-full cursor-pointer items-center gap-3 rounded-2xl border bg-linear-to-b from-raised to-panel px-3 shadow-lg shadow-black/40 outline-none hover:border-accent focus-visible:border-accent ${selected === c.id || over?.id === c.id ? "border-accent ring-4 ring-accent/15" : "border-line"}`}
              onPointerDown={(e) => down(e, c.x, c.y)}
              onPointerMove={(e) => {
                const m = moved(e);
                if (m) setDrag({ id: c.id, x: m.s.x + m.dx / view.k, y: m.s.y + m.dy / view.k });
              }}
              onPointerUp={(e) => {
                e.stopPropagation();
                if (drag) onChange(change<Card>(doc, c.id, { x: snap(drag.x), y: snap(drag.y) }));
                else if (start.current) (setLink(undefined), onSelect(c.id));
                end();
              }}
              onPointerCancel={end}
              onKeyDown={(e) => {
                const by = ({ ArrowLeft: [-20, 0], ArrowRight: [20, 0], ArrowUp: [0, -20], ArrowDown: [0, 20] } as Record<string, [number, number]>)[e.key];
                if (by) onChange(change<Card>(doc, c.id, { x: c.x + by[0], y: c.y + by[1] }));
                else if (e.key === "Enter" || e.key === " ") onSelect(c.id);
                else return;
                e.preventDefault();
              }}
            >
              <Logo card={c} />
              <span className="min-w-0">
                <span title={c.name} className="block truncate text-sm font-bold text-white">{c.name}</span>
                {wrong ? <span title="It does not run there: move it out of the box, or choose where it runs" className="block truncate text-xs text-yellow">outside {wrong.name}</span> : <span className="block truncate text-xs text-dim">{brief(c).find((b) => b !== c.name) ?? KINDS[c.kind].label}</span>}
              </span>
            </div>
            <span className="pointer-events-none absolute -top-2.5 right-1.5 flex">
              <Left count={left.get(c.id)} />
            </span>
            {HANDLES.map((side) => (
              <span
                key={side}
                title="Drag to another card to link them"
                className={`absolute grid size-7 -translate-1/2 cursor-crosshair touch-none place-items-center group-hover:opacity-100 ${side} ${selected === c.id || wire?.fixed === c.id ? "" : "opacity-0"}`}
                onPointerDown={(e) => down(e, 0, 0)}
                onPointerMove={(e) => moved(e) && setWire({ fixed: c.id, ...world(e.clientX, e.clientY) })}
                onPointerUp={(e) => (e.stopPropagation(), dropWire())}
                onPointerCancel={end}
              >
                <span className="size-3 rounded-full border-2 border-accent bg-bg" />
              </span>
            ))}
          </div>
          );
        })}
        {chosen && (
          <>
            {(["from", "to"] as const).map((side) => (
              <span
                key={side}
                title="Drag this end to another card"
                className="absolute grid size-8 -translate-1/2 cursor-grab touch-none place-items-center"
                style={{ left: chosen.ends[side].x, top: chosen.ends[side].y }}
                onPointerDown={(e) => down(e, 0, 0)}
                onPointerMove={(e) => moved(e) && setWire({ fixed: chosen[side === "from" ? "to" : "from"], ...world(e.clientX, e.clientY), moving: { link: chosen, end: side } })}
                onPointerUp={(e) => (e.stopPropagation(), dropWire())}
                onPointerCancel={end}
              >
                <span className="size-3.5 rounded-full border-2 border-bg bg-accent ring-2 ring-accent/40" />
              </span>
            ))}
            {!wire && (
              <div className={`${FLOAT} absolute flex -translate-1/2 items-center gap-1 !rounded-xl border-accent/50 p-1`} style={bar(chosen)} onPointerDown={(e) => e.stopPropagation()}>
                <input value={chosen.label} maxLength={60} placeholder="what passes here" aria-label="What passes in this link" onChange={(e) => onChange({ ...doc, links: doc.links.map((x) => (idOf(x) === idOf(chosen) ? { ...x, label: e.target.value } : x)) }, idOf(chosen))} className="w-36 bg-transparent px-2 text-xs outline-none placeholder:text-dim" />
                <button
                  title="Turn it around"
                  aria-label="Turn the link around"
                  className="rounded-lg p-1.5 text-dim hover:bg-selected hover:text-white"
                  onClick={() => {
                    onChange({ ...doc, links: doc.links.map((x) => (idOf(x) === idOf(chosen) ? { ...x, from: x.to, to: x.from } : x)) });
                    setLink(idOf({ from: chosen.to, to: chosen.from }));
                  }}
                >
                  <Icon name="reset" className="size-3.5" />
                </button>
                <button title="Remove (Delete)" aria-label="Remove the link" className="rounded-lg p-1.5 text-dim hover:bg-selected hover:text-red" onClick={() => cut(chosen)}>
                  <Icon name="trash" className="size-3.5" />
                </button>
              </div>
            )}
          </>
        )}
      </div>
      {!doc.cards.length && <p className="pointer-events-none absolute inset-0 grid place-items-center text-dim">Add the first part below, or ask the AI for it.</p>}
    </div>
      {children(
        <button onClick={fit} title="Show all" aria-label={`Zoom ${Math.round(view.k * 100)}%: show all`} className="flex items-center gap-2 rounded-lg px-2 py-2 text-xs text-dim tabular-nums hover:bg-selected hover:text-white">
          {Math.round(view.k * 100)}% <Icon name="expand" className="size-3.5" />
        </button>,
      )}
    </div>
  );
}

const Left = ({ count }: { count?: number }) => !!count && <span className="shrink-0 rounded-full border border-yellow/35 bg-[color-mix(in_srgb,var(--color-yellow)_14%,var(--color-bg))] px-2 text-[0.68rem] leading-[1.15rem] whitespace-nowrap text-yellow">{count} to decide</span>;

/** Black on every ground: there is no version of them for dark ones. */
const BLACK = new Set(["express", "kafka", "nextjs", "socketio"]);
/** Too dark for a dark ground: only their shape is left, in white. */
const SHAPE = new Set(["expo", "pinecone", "pusher", "sentry", "temporal"]);
export const onDark = (logo: string) => (BLACK.has(logo) ? "invert" : SHAPE.has(logo) ? "brightness-0 invert" : "");
/** Beside the link, so that its ends stay free to be dragged. */
const bar = ({ ends: { from, to }, x, y }: Line) => (Math.abs(to.x - from.x) > Math.abs(to.y - from.y) ? { left: x, top: Math.max(from.y, to.y) + 44 } : { left: x + 140, top: y });
const HANDLES = ["top-1/2 left-0", "top-1/2 left-full", "top-0 left-1/2", "top-full left-1/2"];
export function Logo({ card, small }: { card: Card; small?: boolean }) {
  const logo = logoOf(card);
  return (
    <span className={`grid shrink-0 place-items-center ${small ? "size-7 rounded-lg" : "size-11 rounded-xl"} ${TONE[toneOf(card.kind)]}`}>
      {logo ? <img src={iconImage(logo)} alt="" draggable={false} className={`${small ? "size-4" : "size-6"} object-contain ${onDark(logo)}`} /> : <Icon name={KIND_ICON[card.kind]} className={small ? "size-4" : "size-5"} />}
    </span>
  );
}
