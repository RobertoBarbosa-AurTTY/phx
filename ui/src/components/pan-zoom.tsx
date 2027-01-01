import { type PointerEvent, type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Icon } from "./icons";

const MIN = 0.25;
const MAX = 2;
const SIDE = 28;
const TOOL = "grid h-8 min-w-8 place-items-center rounded-lg px-2 text-xs text-dim tabular-nums hover:bg-selected hover:text-white";

/** A drawing moved by its background and zoomed by the wheel, as in the architecture tab. It fits by itself until it is moved. */
export function PanZoom({ width, height, bottom, right = 0, top = 0, label, plain, children }: { width: number; height: number; /** Room taken by what floats below. */ bottom: number; /** And at the right. */ right?: number; /** And above. */ top?: number; label: string; /** Without the dots, and with the buttons below. */ plain?: boolean; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ x: 0, y: 0, k: 1 });
  const moved = useRef(false);
  const start = useRef<{ px: number; py: number; x: number; y: number }>(undefined);

  const fit = useCallback(() => {
    const el = box.current;
    if (!el) return;
    const [w, h] = [Math.max(200, el.clientWidth - right - SIDE * 2), Math.max(200, el.clientHeight - SIDE - top - bottom)];
    const k = Math.max(MIN, Math.min(1.25, w / width, h / height));
    setView({ k, x: SIDE + (w - width * k) / 2, y: SIDE + top + Math.max(0, (h - height * k) / 2) });
  }, [width, height, bottom, right, top]);
  useLayoutEffect(() => {
    if (!moved.current) fit();
    const seen = new ResizeObserver(() => !moved.current && fit());
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, [fit]);

  /** Zooms keeping still the point (px, py) of the box. */
  const zoomAt = useCallback((factor: number, px: number, py: number) => {
    moved.current = true;
    setView((v) => {
      const k = Math.min(MAX, Math.max(MIN, v.k * factor));
      return { k, x: px - ((px - v.x) * k) / v.k, y: py - ((py - v.y) * k) / v.k };
    });
  }, []);
  // React listens to the wheel without being able to stop the page's zoom.
  useEffect(() => {
    const el = box.current!;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      zoomAt(Math.exp(-e.deltaY / 600), e.clientX - r.left, e.clientY - r.top);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [zoomAt]);
  /** Back to the middle, all in sight; from here it fits by itself again. */
  const center = () => {
    moved.current = false;
    fit();
  };
  const step = (factor: number) => zoomAt(factor, box.current!.clientWidth / 2, box.current!.clientHeight / 2);

  const down = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button || (e.target as Element).closest("button")) return; // a card is clicked, not dragged
    e.currentTarget.setPointerCapture(e.pointerId);
    start.current = { px: e.clientX, py: e.clientY, x: view.x, y: view.y };
  };
  const dots = 20 * view.k;
  return (
    <>
      <div
        ref={box}
        role="group"
        aria-label={label}
        className="absolute inset-0 cursor-grab touch-none overflow-hidden select-none active:cursor-grabbing"
        style={plain ? undefined : { backgroundImage: "radial-gradient(var(--color-line) 1px, transparent 1px)", backgroundSize: `${dots}px ${dots}px`, backgroundPosition: `${view.x}px ${view.y}px` }}
        onPointerDown={down}
        onPointerMove={(e) => {
          const s = start.current;
          if (!s) return;
          moved.current = true;
          setView((v) => ({ ...v, x: s.x + e.clientX - s.px, y: s.y + e.clientY - s.py }));
        }}
        onPointerUp={() => (start.current = undefined)}
        onPointerCancel={() => (start.current = undefined)}
        onDoubleClick={(e) => !(e.target as Element).closest("button") && center()}
      >
        <div className="absolute top-0 left-0 origin-top-left" style={{ width, height, transform: `translate(${view.x}px, ${view.y}px) scale(${view.k})` }}>
          {children}
        </div>
      </div>
      <div className={`absolute right-4 ${plain ? "bottom-3" : "top-4"} flex items-center rounded-xl border border-line bg-panel p-1 shadow-lg shadow-black/40`}>
        <button onClick={() => step(1 / 1.25)} aria-label="Zoom out" title="Zoom out" className={TOOL}>
          <Icon name="minus" className="size-3.5" />
        </button>
        <span className="min-w-10 text-center text-xs text-dim tabular-nums">{Math.round(view.k * 100)}%</span>
        <button onClick={() => step(1.25)} aria-label="Zoom in" title="Zoom in" className={TOOL}>
          <Icon name="plus" className="size-3.5" />
        </button>
        <button onClick={center} aria-label="Center" title="Center (or double-click the background)" className={TOOL}>
          <Icon name="expand" className="size-3.5" />
        </button>
      </div>
    </>
  );
}
