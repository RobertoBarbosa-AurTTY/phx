import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, type SimulationLinkDatum, type SimulationNodeDatum } from "d3-force";
import { select } from "d3-selection";
import { zoom, zoomIdentity, type ZoomTransform } from "d3-zoom";
import type { MapData } from "@/lib/graph";
import { Synapses } from "./synapses";

/**
 * The living graph on a canvas: physics, zoom, pan, dragging and the light that follows the mouse.
 * React only owns what is around it (search, buttons, the open subject).
 */
interface Node extends SimulationNodeDatum {
  id: number;
  x: number;
  y: number;
  r: number;
  depth: number;
  book: number;
  title: string;
  /** How lit it is, 0 to 1; moves softly towards its target. */
  lit: number;
}
interface Link extends SimulationLinkDatum<Node> {
  source: Node;
  target: Node;
  /** undefined = table of contents. */
  same?: number;
}
export interface GraphView {
  setColors: (colors: string[]) => void;
  /** Keeps these lit and the rest dim; undefined = all. */
  setMatches: (ids: Set<number> | undefined) => void;
  /** `inset`: pixels covered by the panel on the right. */
  select: (id: number | undefined, inset?: number) => void;
  /** Impulses and pulsing on or off. */
  setAlive: (on: boolean) => void;
  zoomBy: (factor: number) => void;
  fit: () => void;
  /** Where a node is on the canvas, the zoom, and what is running (used by tests). */
  locate: (id: number) => { x: number; y: number; k: number };
  activity: () => { impulses: number; flashes: number };
  destroy: () => void;
}

const DIM = 0.1;
/** Zoom at which the names of each depth start to show. */
const NAMES_AT = [0, 0.75, 1.5, 2.3, 3];
const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const ease = (t: number) => (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2);

/** A name for each node that stays when others come and go: a new memory must not move the books. */
export function idsOf(graph: MapData): number[] {
  const seen = new Map<number, number>();
  return graph.nodes.map((n) => {
    const text = `${graph.nodes[n.book]?.title}/${n.depth}/${n.title}`;
    let hash = 0;
    for (let i = 0; i < text.length; i++) hash = (Math.imul(hash, 31) + text.charCodeAt(i)) | 0;
    const times = seen.get(hash) ?? 0; // every book has its "Summary"
    seen.set(hash, times + 1);
    return (hash + Math.imul(times, 0x9e3779b1)) | 0;
  });
}

/** The settled places of one map, in this browser. */
function placeOf(graph: MapData) {
  const ids = idsOf(graph);
  // One per kind of map, so old ones do not pile up: the biggest is the books'.
  const name = `phx-map-${graph.nodes.length < 200 ? "small" : "big"}`;
  return {
    /** Where each node was: undefined for a new one. `alpha`: how far from settled. */
    read(): { at: ([number, number] | undefined)[]; alpha: number } | undefined {
      try {
        const saved = JSON.parse(localStorage.getItem(name) ?? "null") as { ids: number[]; at: number[]; alpha: number } | null;
        if (!saved) return undefined;
        const places = new Map(saved.ids.map((id, i) => [id, [saved.at[i * 2]!, saved.at[i * 2 + 1]!] as [number, number]]));
        const at = ids.map((id) => places.get(id));
        const known = at.filter(Boolean).length;
        // Another map altogether settles from the start; a few new nodes only need to find room.
        if (known < ids.length / 2) return undefined;
        return { at, alpha: known === ids.length ? saved.alpha : Math.max(saved.alpha, 0.05) };
      } catch {
        return undefined;
      }
    },
    keep(at: number[], alpha: number) {
      try {
        localStorage.setItem(name, JSON.stringify({ ids, at, alpha }));
      } catch {} // no room or not allowed: it settles again next time
    },
  };
}

export function createGraphView(canvas: HTMLCanvasElement, graph: MapData, onPick: (id: number | undefined) => void): GraphView {
  const ctx = canvas.getContext("2d")!;
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const ink = { bg: css("--color-panel"), text: css("--color-text"), white: css("--color-white"), dim: css("--color-dim"), accent: css("--color-accent") };
  const family = getComputedStyle(canvas).fontFamily;

  // ---- the bodies
  const books = [...new Set(graph.nodes.map((n) => n.book))];
  const around: Set<number>[] = graph.nodes.map(() => new Set());
  for (const [a, b] of [...graph.tree, ...graph.same]) {
    around[a]!.add(b);
    around[b]!.add(a);
  }
  const parent = new Map(graph.tree.map(([p, c]) => [c, p]));
  // A map with few nodes is seen from closer, so its bodies are smaller to look the same.
  const few = graph.nodes.length < 200;
  // Where size is the message, the names wait for the mouse or for more zoom.
  const sized = graph.nodes.some((n) => n.size !== undefined);
  const nodes: Node[] = [];
  graph.nodes.forEach((n, id) => {
    const from = nodes[parent.get(id) ?? -1];
    const turn = (books.indexOf(n.book) / books.length) * 2 * Math.PI;
    // Each subject starts near its parent, at the golden angle: the same books always settle the same way.
    const [cx, cy, d] = from ? [from.x, from.y, n.depth === 1 ? 90 : 30] : [Math.cos(turn) * 380, Math.sin(turn) * 300, 0];
    nodes.push({
      id,
      x: cx + d * Math.cos(id * 2.39996),
      y: cy + d * Math.sin(id * 2.39996),
      r: n.depth === 0 ? (few ? 7 : 15) : n.size !== undefined ? 2 + 3.5 * Math.sqrt(n.size) : (n.depth === 1 ? 4.5 : 2.6) + Math.sqrt(around[id]!.size) * 0.7,
      depth: n.depth,
      book: n.book,
      title: n.title,
      lit: 1,
    });
  });
  const links: Link[] = [
    ...graph.tree.map(([a, b]): Link => ({ source: nodes[a]!, target: nodes[b]! })),
    ...graph.same.map(([a, b, same]): Link => ({ source: nodes[a]!, target: nodes[b]!, same })),
  ];
  const sim = forceSimulation(nodes)
    .force("charge", forceManyBody<Node>().strength((n) => (n.depth === 0 ? -420 : n.depth === 1 ? -70 : -26)).distanceMax(420))
    .force("link", forceLink<Node, Link>(links).distance((l) => (l.same ? 90 : l.source.depth === 0 ? 70 : 20)).strength((l) => (l.same ? (l.source.book === l.target.book ? 0.02 : 0.012) : 0.6)))
    .force("x", forceX<Node>(0).strength(0.028))
    .force("y", forceY<Node>(0).strength(0.036))
    .force("collide", forceCollide<Node>((n) => n.r + 2))
    .velocityDecay(0.35)
    .stop();
  // Settling takes seconds of work with thousands of subjects. It is done in view, one step a frame, and where each
  // one is gets kept, at the end or on leaving: the next time the map opens ready, or goes on from there.
  const place = placeOf(graph);
  const kept = place.read();
  if (kept) {
    for (const n of nodes) {
      const up = nodes[parent.get(n.id) ?? -1];
      // A new one starts beside what it is in, which comes before it and already has its place.
      const beside: [number, number] = up ? [up.x + 20 * Math.cos(n.id), up.y + 20 * Math.sin(n.id)] : [n.x, n.y];
      [n.x, n.y] = kept.at[n.id] ?? beside;
    }
    sim.alpha(kept.alpha);
  } else {
    const until = performance.now() + 100;
    while (performance.now() < until && sim.alpha() > sim.alphaMin()) sim.tick();
  }
  let pulled = false; // a map the user pulled about is not the one to keep
  const keep = () => {
    if (!pulled) place.keep(nodes.flatMap((n) => [Math.round(n.x), Math.round(n.y)]), sim.alpha() > sim.alphaMin() ? sim.alpha() : 0);
  };

  // ---- the impulses
  const synapses = new Synapses(links.flatMap((l, index) => (l.same ? [{ index, a: l.source.id, b: l.target.id }] : [])));
  const lengthOf = (i: number) => Math.hypot(links[i]!.source.x - links[i]!.target.x, links[i]!.source.y - links[i]!.target.y);
  let alive = !calm;
  let inView = true;
  let before = 0;
  /** A soft light of each colour, drawn once: gradients are too slow to make on every frame. */
  const lights = new Map<string, HTMLCanvasElement>();
  const light = (color: string) => {
    let c = lights.get(color);
    if (!c) {
      c = document.createElement("canvas");
      c.width = c.height = 64;
      const g = c.getContext("2d")!;
      const fade = g.createRadialGradient(32, 32, 0, 32, 32, 32);
      fade.addColorStop(0, color);
      fade.addColorStop(0.35, `color-mix(in srgb, ${color} 40%, transparent)`);
      fade.addColorStop(1, `color-mix(in srgb, ${color} 0%, transparent)`);
      g.fillStyle = fade;
      g.fillRect(0, 0, 64, 64);
      lights.set(color, c);
    }
    return c;
  };
  const shine = (color: string, x: number, y: number, r: number) => ctx.drawImage(light(color), x - r, y - r, r * 2, r * 2);

  // ---- what is shown
  let colors: string[] = [];
  let matches: Set<number> | undefined;
  let hover: Node | undefined;
  let chosen: Node | undefined;
  let view: ZoomTransform = zoomIdentity;
  let [w, h, dpr] = [0, 0, 1];
  let touched = false; // until the user moves it, the graph keeps itself in the frame
  let flight: { from: [number, number, number]; to: [number, number, number]; start: number } | undefined;
  let frame = 0;
  /** Whether the bodies must be painted again. The impulses alone do not: they run over what is already painted. */
  let dirty = true;
  const next = () => (frame ||= requestAnimationFrame(tick));
  const wake = () => {
    dirty = true;
    next();
  };
  // Thousands of links, bodies and names are too slow to draw on every frame, so what is still is kept painted: the
  // links under the light, the bodies and the names over it.
  const [under, over] = [0, 1].map(() => document.createElement("canvas").getContext("2d")!) as [CanvasRenderingContext2D, CanvasRenderingContext2D];

  const frameAll = (): ZoomTransform => {
    let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
    for (const n of nodes) {
      x0 = Math.min(x0, n.x);
      y0 = Math.min(y0, n.y);
      x1 = Math.max(x1, n.x);
      y1 = Math.max(y1, n.y);
    }
    const k = Math.min(few ? 1.3 : 2, w / (x1 - x0 + 90), h / (y1 - y0 + 90));
    return zoomIdentity.translate(w / 2, h / 2).scale(k).translate(-(x0 + x1) / 2, -(y0 + y1) / 2);
  };

  const behavior = zoom<HTMLCanvasElement, unknown>()
    .scaleExtent([0.15, 9])
    .filter((e: MouseEvent | TouchEvent) => !("button" in e && e.button) && (e.type === "wheel" || ("touches" in e && e.touches.length > 1) || !at(e)))
    .on("zoom", (e: { transform: ZoomTransform; sourceEvent: Event | null }) => {
      view = e.transform;
      if (e.sourceEvent) {
        touched = true;
        flight = undefined;
      }
      wake();
    });
  const root = select(canvas).call(behavior).on("dblclick.zoom", null);
  const setView = (t: ZoomTransform) => root.call(behavior.transform, t);

  /** Glides to (x, y) of the graph at zoom k. */
  const fly = (x: number, y: number, k: number) => {
    if (calm) return setView(zoomIdentity.translate(w / 2 - x * k, h / 2 - y * k).scale(k));
    const [cx, cy] = view.invert([w / 2, h / 2]);
    flight = { from: [cx, cy, view.k], to: [x, y, k], start: performance.now() };
    wake();
  };

  // ---- the mouse
  function at(e: MouseEvent | TouchEvent): Node | undefined {
    const p = "touches" in e ? e.touches[0] : e;
    if (!p) return;
    const box = canvas.getBoundingClientRect();
    const [x, y] = view.invert([p.clientX - box.left, p.clientY - box.top]);
    let best: Node | undefined;
    let near = Infinity;
    for (const n of nodes) {
      const d = Math.hypot(n.x - x, n.y - y) - radius(n);
      if (d < near) [near, best] = [d, n];
    }
    return near * view.k < 7 ? best : undefined;
  }
  // Bodies grow slower than the space between them, so zooming in opens the graph.
  const radius = (n: Node) => n.r / Math.max(0.6, view.k ** 0.4);

  let held: { node: Node; x: number; y: number; moved: boolean } | undefined;
  const onDown = (e: PointerEvent) => {
    const node = e.button ? undefined : at(e);
    if (!node) return;
    canvas.setPointerCapture(e.pointerId);
    held = { node, x: e.clientX, y: e.clientY, moved: false };
  };
  const onMove = (e: PointerEvent) => {
    if (held) {
      if (!held.moved && Math.hypot(e.clientX - held.x, e.clientY - held.y) < 4) return;
      const box = canvas.getBoundingClientRect();
      if (!held.moved) sim.alphaTarget(0.25);
      held.moved = touched = pulled = true;
      [held.node.fx, held.node.fy] = view.invert([e.clientX - box.left, e.clientY - box.top]);
      return wake();
    }
    const now = e.pointerType === "touch" ? undefined : at(e);
    if (now !== hover) {
      hover = now;
      canvas.style.cursor = now ? "pointer" : "grab";
      wake();
    }
  };
  const onUp = (e: PointerEvent) => {
    if (!held) return;
    held.node.fx = held.node.fy = null;
    sim.alphaTarget(0);
    if (!held.moved && e.type === "pointerup") onPick(held.node.id);
    held = undefined;
    wake();
  };
  const onLeave = () => {
    hover = undefined;
    wake();
  };
  const onClick = (e: MouseEvent) => !at(e) && onPick(undefined);
  canvas.addEventListener("pointerdown", onDown);
  canvas.addEventListener("pointermove", onMove);
  canvas.addEventListener("pointerup", onUp);
  canvas.addEventListener("pointercancel", onUp);
  canvas.addEventListener("pointerleave", onLeave);
  canvas.addEventListener("click", onClick);

  /** The middle handle of the curve of a link, and a point on it. */
  const bend = (a: Node, b: Node): [number, number] => [(a.x + b.x) / 2 + (b.y - a.y) * 0.12, (a.y + b.y) / 2 - (b.x - a.x) * 0.12];
  const along = ({ source: a, target: b }: Link, t: number): [number, number] => {
    const [cx, cy] = bend(a, b);
    const u = 1 - t;
    return [u * u * a.x + 2 * u * t * cx + t * t * b.x, u * u * a.y + 2 * u * t * cy + t * t * b.y];
  };

  // ---- one frame
  function tick(now: number) {
    frame = 0;
    let busy = false;
    if (sim.alpha() > sim.alphaMin() || sim.alphaTarget() > 0) {
      sim.tick();
      busy = dirty = true;
      if (sim.alpha() <= sim.alphaMin()) keep();
      if (!touched && w) setView(frameAll());
    }
    if (flight) {
      const t = Math.min(1, (now - flight.start) / 650);
      const e = ease(Math.max(0, t));
      const [x, y] = [0, 1].map((i) => flight!.from[i]! + (flight!.to[i]! - flight!.from[i]!) * e) as [number, number];
      const k = flight.from[2] * (flight.to[2] / flight.from[2]) ** e;
      if (t === 1) flight = undefined;
      setView(zoomIdentity.translate(w / 2 - x * k, h / 2 - y * k).scale(k));
      busy = dirty = true;
    }
    const focus = held?.node ?? hover ?? chosen;
    if (alive && inView && w) {
      // After a pause (another tab, out of sight) it goes on from where it was, without a jump.
      synapses.step(Math.min(0.05, (now - before) / 1000), lengthOf, focus?.id);
      busy = true;
    }
    before = now;
    for (const n of nodes) {
      const target = focus ? (n === focus || around[focus.id]!.has(n.id) ? 1 : DIM) : matches && !matches.has(n.id) ? DIM : 1;
      if (Math.abs(target - n.lit) > 0.01) {
        n.lit = calm ? target : n.lit + (target - n.lit) * 0.16;
        busy = dirty = true;
      } else if (n.lit !== target) {
        n.lit = target;
        dirty = true;
      }
    }
    draw(focus, now);
    if (busy) next();
  }

  /** From here on, `c` draws in the units of the graph. */
  const inGraph = (c: CanvasRenderingContext2D) => c.setTransform(dpr * view.k, 0, 0, dpr * view.k, dpr * view.x, dpr * view.y);
  const clear = (c: CanvasRenderingContext2D) => {
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.clearRect(0, 0, canvas.width, canvas.height);
  };
  const body = (c: CanvasRenderingContext2D, n: Node, r: number) => {
    c.globalAlpha = n.lit;
    c.fillStyle = colors[n.id] ?? ink.dim;
    c.beginPath();
    c.arc(n.x, n.y, r, 0, 2 * Math.PI);
    c.fill();
  };

  function draw(focus: Node | undefined, now: number) {
    if (dirty) paint(focus);
    dirty = false;
    clear(ctx);
    ctx.globalAlpha = 1;
    ctx.drawImage(under.canvas, 0, 0);
    if (alive) lightUp(now);
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.drawImage(over.canvas, 0, 0);
  }

  /** What stays the same while only the light moves. */
  function paint(focus: Node | undefined) {
    const { k } = view;
    const [x0, y0] = view.invert([-40, -40]);
    const [x1, y1] = view.invert([w + 40, h + 40]);
    clear(under);
    inGraph(under);

    for (const l of links) {
      const { source: a, target: b } = l;
      if (Math.max(a.x, b.x) < x0 || Math.min(a.x, b.x) > x1 || Math.max(a.y, b.y) < y0 || Math.min(a.y, b.y) > y1) continue;
      const own = focus && (a === focus || b === focus);
      const lit = own ? Math.min(a.lit, b.lit) : focus ? Math.min(a.lit, b.lit, DIM * 1.5) : Math.min(a.lit, b.lit);
      under.globalAlpha = lit * (own ? 0.9 : l.same ? 0.2 : 0.3);
      under.strokeStyle = own && l.same ? ink.accent : l.same ? ink.text : (colors[a.id] ?? ink.dim);
      under.lineWidth = (own ? 1.6 : l.same ? 0.5 + l.same : 0.8) / k;
      under.beginPath();
      under.moveTo(a.x, a.y);
      if (l.same) {
        // A light curve tells the links of meaning from the straight ones of the table of contents.
        under.quadraticCurveTo(...bend(a, b), b.x, b.y);
      } else under.lineTo(b.x, b.y);
      under.stroke();
    }

    clear(over);
    inGraph(over);
    const seen = nodes.filter((n) => n.x > x0 && n.x < x1 && n.y > y0 && n.y < y1);
    for (const n of seen) {
      body(over, n, radius(n) * (n === focus ? 1.25 : 1));
      if (n === chosen || n === focus) {
        over.strokeStyle = ink.white;
        over.lineWidth = 1.8 / k;
        over.stroke();
      }
    }
    over.setTransform(dpr, 0, 0, dpr, 0, 0);

    // Names, the important ones first; one that would cover another waits for more zoom.
    const near = focus && around[focus.id]!;
    const rank = (n: Node) => (n === focus ? -2 : n.depth === 0 ? -1 : near?.has(n.id) ? 0 : n.depth);
    const taken: [number, number, number, number][] = [];
    over.textAlign = "center";
    over.textBaseline = "top";
    for (const n of seen.sort((a, b) => rank(a) - rank(b) || b.r - a.r)) {
      const from = NAMES_AT[Math.min(n.depth + (sized && n.depth ? 1 : 0), NAMES_AT.length - 1)]!;
      const called = n === focus || near?.has(n.id) || (matches?.has(n.id) && matches.size <= 25);
      const alpha = n.lit * (called || !n.depth ? 1 : Math.min(1, (k - from) / 0.35));
      if (alpha < 0.15) continue;
      const size = n.depth === 0 ? 13 : n === focus ? 13 : n.depth === 1 ? 11.5 : 11;
      over.font = `${n.depth === 0 || n === focus ? 700 : 400} ${size}px ${family}`;
      const name = n.title.length > 38 && n !== focus ? `${n.title.slice(0, 37)}…` : n.title;
      const half = over.measureText(name).width / 2 + 4;
      const [x, y] = [Math.max(half, Math.min(w - half, view.applyX(n.x))), view.applyY(n.y) + radius(n) * k + 5];
      if (n !== focus && taken.some(([a, b, c, d]) => x - half < c && x + half > a && y < d && y + size + 3 > b)) continue;
      taken.push([x - half, y, x + half, y + size + 3]);
      over.globalAlpha = alpha;
      over.lineJoin = "round";
      over.lineWidth = 4;
      over.strokeStyle = ink.bg;
      over.strokeText(name, x, y);
      over.fillStyle = n.depth === 0 || n === focus ? ink.white : ink.text;
      over.fillText(name, x, y);
    }
  }

  /** The breath of the books, the flashes and the impulses. */
  function lightUp(now: number) {
    const { k } = view;
    inGraph(ctx);
    // Light adds up where it crosses, like real light.
    ctx.globalCompositeOperation = "lighter";
    for (const n of nodes) {
      const flash = synapses.flashes.get(n.id) ?? 0;
      // Books breathe slowly, each at its own time.
      const breath = n.depth === 0 ? 0.3 + 0.2 * Math.sin(now / 900 + n.id) : 0;
      if (flash + breath <= 0.01) continue;
      const color = colors[n.id] ?? ink.dim;
      const r = radius(n);
      ctx.globalAlpha = n.lit * Math.min(1, breath + flash * 0.9);
      shine(color, n.x, n.y, r * (n.depth === 0 ? 2.6 + breath : 3) + (flash * 7) / k);
      if (flash) {
        // The wave that leaves the subject when the impulse arrives.
        ctx.globalAlpha = n.lit * flash * 0.7;
        ctx.strokeStyle = color;
        ctx.lineWidth = 1.2 / k;
        ctx.beginPath();
        ctx.arc(n.x, n.y, r + ((1 - flash) * 16) / k, 0, 2 * Math.PI);
        ctx.stroke();
      }
    }
    ctx.lineCap = "round";
    for (const p of synapses.impulses) {
      const l = links[p.link]!;
      const [from, to] = [nodes[p.from]!, nodes[p.to]!];
      const lit = Math.min(from.lit, to.lit);
      const color = colors[p.from] ?? ink.dim;
      // The tail is a fixed length on screen.
      const at = (t: number) => along(l, p.from === l.source.id ? t : 1 - t);
      const tail = Math.min(0.45, 46 / k / Math.max(1, lengthOf(p.link)));
      ctx.strokeStyle = color;
      for (let i = 0; i < 6; i++) {
        const [t0, t1] = [p.t - (tail * (i + 1)) / 6, p.t - (tail * i) / 6];
        if (t1 <= 0) break;
        const [q0, q1] = [at(Math.max(0, t0)), at(t1)];
        ctx.globalAlpha = lit * (1 - i / 6) * 0.9;
        ctx.lineWidth = (2.4 - i * 0.3) / k;
        ctx.beginPath();
        ctx.moveTo(...q0);
        ctx.lineTo(...q1);
        ctx.stroke();
      }
      const head = at(p.t);
      ctx.globalAlpha = lit;
      shine(color, ...head, 9 / k);
      ctx.fillStyle = ink.white;
      ctx.beginPath();
      ctx.arc(...head, 1.6 / k, 0, 2 * Math.PI);
      ctx.fill();
    }
    ctx.globalCompositeOperation = "source-over";
    // One that was reached swells; the rest are already painted.
    for (const id of synapses.flashes.keys()) body(ctx, nodes[id]!, radius(nodes[id]!) * (1 + synapses.flashes.get(id)! * 0.35));
  }

  const watch = new ResizeObserver(([e]) => {
    const old = [w, h];
    [w, h, dpr] = [e!.contentRect.width, e!.contentRect.height, devicePixelRatio || 1];
    if (!w || !h) return;
    for (const c of [canvas, under.canvas, over.canvas]) [c.width, c.height] = [Math.round(w * dpr), Math.round(h * dpr)];
    dirty = true;
    // Same centre in the new size, or the whole graph when nothing was moved yet.
    if (!touched) setView(frameAll());
    else setView(zoomIdentity.translate(view.x + (w - old[0]!) / 2, view.y + (h - old[1]!) / 2).scale(view.k));
    draw(chosen, performance.now()); // now: a resized canvas is blank until drawn
    wake();
  });
  watch.observe(canvas);
  // Out of sight it rests, and so does the computer.
  const sight = new IntersectionObserver(([e]) => {
    inView = e!.isIntersecting;
    if (inView) wake();
  });
  sight.observe(canvas);
  canvas.style.cursor = "grab";

  return {
    setColors(next) {
      // A canvas does not know CSS variables.
      colors = next.map((c) => (c.startsWith("var(") ? css(c.slice(4, -1)) : c));
      wake();
    },
    setMatches(ids) {
      matches = ids;
      wake();
    },
    select(id, inset = 0) {
      chosen = id === undefined ? undefined : nodes[id];
      if (chosen) {
        touched = true;
        // The subject and everything it connects to, in the part the panel leaves free.
        const all = [chosen, ...[...around[chosen.id]!].map((i) => nodes[i]!)];
        const [xs, ys] = [all.map((n) => n.x), all.map((n) => n.y)];
        const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
        const k = Math.max(0.3, Math.min(2.4, (w - inset - 150) / (x1 - x0 + 1), (h - 90) / (y1 - y0 + 1)));
        fly((x0 + x1) / 2 + inset / 2 / k, (y0 + y1) / 2, k);
      }
      wake();
    },
    setAlive(on) {
      alive = on;
      if (!on) synapses.clear();
      wake();
    },
    zoomBy(factor) {
      touched = true;
      const [x, y] = view.invert([w / 2, h / 2]);
      fly(x, y, Math.min(9, Math.max(0.15, (flight?.to[2] ?? view.k) * factor)));
    },
    fit() {
      const t = frameAll();
      const [x, y] = t.invert([w / 2, h / 2]);
      fly(x, y, t.k);
    },
    locate: (id) => ({ x: view.applyX(nodes[id]!.x), y: view.applyY(nodes[id]!.y), k: view.k }),
    activity: () => ({ impulses: synapses.impulses.length, flashes: synapses.flashes.size }),
    destroy() {
      if (sim.alpha() > sim.alphaMin()) keep();
      cancelAnimationFrame(frame);
      frame = -1; // nothing wakes it again
      watch.disconnect();
      sight.disconnect();
      root.on(".zoom", null);
      canvas.removeEventListener("pointerdown", onDown);
      canvas.removeEventListener("pointermove", onMove);
      canvas.removeEventListener("pointerup", onUp);
      canvas.removeEventListener("pointercancel", onUp);
      canvas.removeEventListener("pointerleave", onLeave);
      canvas.removeEventListener("click", onClick);
    },
  };
}
