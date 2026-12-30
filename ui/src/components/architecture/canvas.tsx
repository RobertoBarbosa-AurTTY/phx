import { iconImage } from "@/lib/api";
import { type PointerEvent, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { type Architecture, CARD, type Card, KINDS, type Kind, addLink, brief, change, curve, logoOf, placeBox, snap, wrongBox } from "@/lib/architecture";
import { Icon } from "../icons";

export const KIND_ICON = { web: "globe", api: "server", worker: "cog", database: "database", queue: "queue", cache: "cache", storage: "disk", service: "cloud", frontend: "window", mobile: "mobile", gateway: "gateway", balancer: "balance", cdn: "network", auth: "shield", realtime: "radio", search: "search", scheduler: "clock", email: "mail", observability: "activity", analytics: "chart", secrets: "key", llm: "sparkles", vectordb: "vectors" } as const satisfies Record<Kind, string>;

interface View {
  x: number;
  y: number;
  k: number;
}
interface Props {
  doc: Architecture;
  selected?: string;
  /** The cards and places with something to decide. */
  open: Set<string>;
  onSelect: (id?: string) => void;
  onChange: (doc: Architecture) => void;
  /** Tells where the middle of what is seen is: new cards go there. */
  middle: { current: () => { x: number; y: number } };
}

/** Where the cards are moved and linked. The background moves the view; the wheel zooms. */
export function Canvas({ doc, selected, open, onSelect, onChange, middle }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View>({ x: 0, y: 0, k: 1 });
  const [drag, setDrag] = useState<{ id: string; x: number; y: number }>();
  const [wire, setWire] = useState<{ from: string; x: number; y: number }>();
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
    const xs = doc.cards.map((c) => c.x);
    const ys = doc.cards.map((c) => c.y);
    const [left, top] = [Math.min(...xs) - 60, Math.min(...ys) - 80];
    const [w, h] = [Math.max(...xs) + CARD.w + 60 - left, Math.max(...ys) + CARD.h + 60 - top];
    const k = Math.min(1.25, r.width / w, r.height / h);
    setView({ k, x: (r.width - w * k) / 2 - left * k, y: (r.height - h * k) / 2 - top * k });
  }, [doc.cards]);
  // Once, when it opens: after that the view is the user's.
  useLayoutEffect(fit, []);
  useEffect(() => {
    middle.current = () => {
      const r = box.current!.getBoundingClientRect();
      const at = world(r.left + r.width / 2, r.top + r.height / 2);
      return { x: at.x - CARD.w / 2, y: at.y - CARD.h / 2 };
    };
  }, [middle, world]);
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
  const over = wire && cards.find((c) => c.id !== wire.from && wire.x >= c.x && wire.x <= c.x + CARD.w && wire.y >= c.y && wire.y <= c.y + CARD.h);
  const dots = 20 * view.k;
  return (
    <div
      ref={box}
      role="group"
      aria-label={`The parts of ${doc.name}`}
      className="relative min-h-0 flex-1 cursor-grab touch-none overflow-hidden select-none active:cursor-grabbing"
      style={{ backgroundImage: "radial-gradient(var(--color-line) 1px, transparent 1px)", backgroundSize: `${dots}px ${dots}px`, backgroundPosition: `${view.x}px ${view.y}px` }}
      onPointerDown={(e) => down(e, view.x, view.y)}
      onPointerMove={(e) => {
        if (e.target !== e.currentTarget) return; // a card or a link is what moves
        const m = moved(e);
        if (m) setView((v) => ({ ...v, x: m.s.x + m.dx, y: m.s.y + m.dy }));
      }}
      onPointerUp={() => {
        if (start.current && !start.current.moved) onSelect(undefined);
        end();
      }}
      onPointerCancel={end}
    >
      <div className="absolute top-0 left-0 origin-top-left" style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.k})` }}>
        {doc.places.map((p) => {
          const b = placeBox(p.id, cards);
          return (
            b && (
              <div key={p.id} className={`absolute rounded-xl border-2 border-dashed bg-raised/40 ${selected === p.id ? "border-accent" : "border-line"}`} style={{ left: b.x, top: b.y, width: b.w, height: b.h }}>
                <button onPointerDown={(e) => e.stopPropagation()} onClick={() => onSelect(p.id)} aria-pressed={selected === p.id} className="flex items-center gap-2 rounded px-3 py-1.5 text-xs font-bold text-dim hover:text-white">
                  <Icon name="box" /> {p.name}
                  <span className="font-normal">{[p.spec.containers, p.spec.hosting].filter(Boolean).join(" · ")}</span>
                  {open.has(p.id) && <Open />}
                </button>
              </div>
            )
          );
        })}
        <svg className="pointer-events-none absolute overflow-visible" width={1} height={1} aria-hidden>
          <defs>
            <marker id="link-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">
              <path d="M0 0L10 5L0 10z" fill="context-stroke" />
            </marker>
          </defs>
          {doc.links.map((l) => {
            const [a, b] = [byId.get(l.from), byId.get(l.to)];
            if (!a || !b) return null;
            const c = curve(a, b);
            const lit = selected === l.from || selected === l.to;
            return (
              <g key={`${l.from}>${l.to}`} stroke={lit ? "var(--color-accent)" : "var(--color-blue)"}>
                <path d={c.d} fill="none" strokeWidth={1.8} markerEnd="url(#link-arrow)" />
                <text x={c.x} y={c.y - 6} textAnchor="middle" fontSize={11} fill={lit ? "var(--color-accent)" : "var(--color-blue)"} stroke="var(--color-bg)" strokeWidth={4} paintOrder="stroke">
                  {l.label}
                </text>
              </g>
            );
          })}
          {wire && <path d={curve(byId.get(wire.from)!, over ?? { x: wire.x - CARD.w / 2, y: wire.y - CARD.h / 2 }).d} fill="none" stroke="var(--color-accent)" strokeWidth={2} strokeDasharray="6 5" />}
        </svg>
        {cards.map((c) => {
          const wrong = wrongBox(c, { cards, places: doc.places });
          return (
          <div key={c.id} className="group absolute" style={{ left: c.x, top: c.y, width: CARD.w, height: CARD.h }}>
            <div
              role="button"
              tabIndex={0}
              aria-pressed={selected === c.id}
              aria-label={`${c.name}, ${KINDS[c.kind].label}`}
              className={`flex h-full cursor-pointer items-center gap-3 rounded-xl border-2 bg-raised px-3 outline-none hover:border-accent focus-visible:border-accent ${selected === c.id || over?.id === c.id ? "border-accent" : "border-line"}`}
              onPointerDown={(e) => down(e, c.x, c.y)}
              onPointerMove={(e) => {
                const m = moved(e);
                if (m) setDrag({ id: c.id, x: m.s.x + m.dx / view.k, y: m.s.y + m.dy / view.k });
              }}
              onPointerUp={(e) => {
                e.stopPropagation();
                if (drag) onChange(change<Card>(doc, c.id, { x: snap(drag.x), y: snap(drag.y) }));
                else if (start.current) onSelect(c.id);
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
                <span className="block truncate text-sm font-bold text-white">{c.name}</span>
                {wrong ? <span title="It does not run there: move it out of the box, or choose where it runs" className="block truncate text-xs text-yellow">outside {wrong.name}</span> : <span className="block truncate text-xs text-dim">{brief(c) || KINDS[c.kind].label}</span>}
              </span>
              {open.has(c.id) && <Open />}
            </div>
            <span
              title="Drag to another card to link them"
              className={`absolute top-1/2 -right-3 grid size-6 -translate-y-1/2 cursor-crosshair touch-none place-items-center rounded-full border-2 border-accent bg-bg text-accent group-hover:opacity-100 ${selected === c.id || wire?.from === c.id ? "" : "opacity-0"}`}
              data-link-from={c.id}
              onPointerDown={(e) => down(e, 0, 0)}
              onPointerMove={(e) => moved(e) && setWire({ from: c.id, ...world(e.clientX, e.clientY) })}
              onPointerUp={(e) => {
                e.stopPropagation();
                if (over) onChange(addLink(doc, c.id, over.id));
                end();
              }}
              onPointerCancel={end}
            >
              <Icon name="plus" className="size-3" />
            </span>
          </div>
          );
        })}
      </div>
      {!doc.cards.length && <p className="pointer-events-none absolute inset-0 grid place-items-center text-dim">Pick a part on the left to start.</p>}
      <button onPointerDown={(e) => e.stopPropagation()} onClick={fit} className="absolute right-3 bottom-3 rounded border border-line bg-panel px-2 py-1 text-xs text-dim hover:text-white">
        {Math.round(view.k * 100)}% · show all
      </button>
    </div>
  );
}

const Open = () => <span title="Something is left to decide" className="ml-auto size-2.5 shrink-0 rounded-full bg-yellow" />;

function Logo({ card }: { card: Card }) {
  const logo = logoOf(card);
  if (!logo)
    return (
      <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-selected text-accent">
        <Icon name={KIND_ICON[card.kind]} className="size-5" />
      </span>
    );
  return (
    <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-white">
      <img src={iconImage(logo)} alt="" draggable={false} className="size-6 object-contain" />
    </span>
  );
}
