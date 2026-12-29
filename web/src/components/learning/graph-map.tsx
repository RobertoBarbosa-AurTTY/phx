"use client";

import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import type { MapData, MapNode } from "@/lib/graph";
import { Icon } from "../icons";
import { createGraphView, type GraphView } from "./graph-view";
import { fold } from "@/lib/format";

const PANEL = 304;

export interface MapProps<N extends MapNode> {
  data?: MapData<N>;
  error: string;
  onReload: () => void;
  /** One line about what is drawn. */
  note: string;
  /** What a node is called, for the search and for who does not see the drawing. */
  noun: string;
  empty: string;
  /** Must not change between renders while the colors are the same. */
  colorOf: (n: N) => string;
  legend: { color: string; text: string }[];
  /** The panel of the open node. */
  details: (id: number, open: (id: number | undefined) => void) => ReactNode;
  /** The switch between the maps, and what only this map has. */
  tabs: ReactNode;
  tools?: ReactNode;
  big: boolean;
  setBig: (on: boolean) => void;
  moving: boolean;
  setMoving: (on: boolean) => void;
}

/** Any map as a living graph: drag, zoom, search, and open a node to see what it connects to. */
export function GraphMap<N extends MapNode>({ data, error, onReload, note, noun, empty, colorOf, legend, details, tabs, tools, big, setBig, moving, setMoving }: MapProps<N>) {
  const [chosen, setChosen] = useState<number>();
  const [query, setQuery] = useState("");
  const canvas = useRef<HTMLCanvasElement>(null);
  const view = useRef<GraphView>(undefined);

  // New data has other numbers for its nodes: the open one is no longer the same.
  const [drawn, setDrawn] = useState(data);
  if (drawn !== data) {
    setDrawn(data);
    setChosen(undefined);
  }

  const found = useMemo(() => {
    const q = fold(query.trim());
    if (!data || q.length < 2) return;
    return data.nodes.flatMap((n, i) => (fold(n.title).includes(q) ? [i] : []));
  }, [data, query]);

  useEffect(() => {
    if (!data?.nodes.length) return;
    const v = createGraphView(canvas.current!, data, setChosen);
    view.current = v;
    Object.assign(canvas.current!, { graphView: v });
    return () => {
      v.destroy();
      view.current = undefined;
    };
  }, [data]);
  useEffect(() => {
    if (data) view.current?.setColors(data.nodes.map(colorOf));
  }, [data, colorOf]);
  useEffect(() => view.current?.setAlive(moving), [data, moving]);
  useEffect(() => view.current?.setMatches(found && new Set(found)), [data, found]);
  useEffect(() => view.current?.select(chosen, canvas.current!.clientWidth > 560 ? PANEL : 0), [chosen]);

  // Esc undoes one thing at a time, before it leaves the page.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (chosen !== undefined) setChosen(undefined);
      else if (query) setQuery("");
      else if (big) setBig(false);
      else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [chosen, query, big]);

  const tool = "group grid size-8 place-items-center hover:bg-selected";

  return (
    <section className={`flex min-w-0 flex-col border-line bg-panel p-4 ${big ? "fixed inset-0 z-40" : "relative h-[36rem] rounded-box border xl:row-span-2 xl:h-auto"}`}>
      <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
        <div className="min-w-0">
          {tabs}
          <p className="mt-1.5 text-xs text-dim">{note}</p>
        </div>
        <div className="flex items-center gap-2 text-xs">
          <label className="flex items-center gap-2 rounded border border-line bg-bg px-2 py-1 focus-within:border-accent">
            <Icon name="search" className="size-3.5 text-dim" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && found?.length && setChosen(found[(found.indexOf(chosen ?? -1) + 1) % found.length])}
              placeholder={`buscar ${noun}`}
              aria-label={`Buscar ${noun}`}
              title="Enter vai para o próximo"
              className="w-32 bg-transparent text-white outline-none placeholder:text-dim"
            />
            {found && <span className="text-dim">{found.length}</span>}
          </label>
          {tools}
        </div>
      </div>

      <div className="relative mt-3 min-h-0 flex-1 overflow-hidden">
        <canvas ref={canvas} aria-label={`Grafo: ${note}. Use a busca para abrir um item pelo teclado.`} role="img" className="absolute inset-0 size-full touch-none" />
        {!data && (
          <div className="absolute inset-0 grid place-content-center gap-3 text-center text-dim">
            {error ? (
              <>
                <p role="alert" className="text-red">
                  {error}
                </p>
                <button onClick={onReload} className="mx-auto rounded bg-selected px-3 py-1.5 font-bold text-text hover:bg-line">
                  Tentar de novo
                </button>
              </>
            ) : (
              <p role="status">ligando os pontos…</p>
            )}
          </div>
        )}
        {data && !data.nodes.length && <p className="absolute inset-0 grid place-content-center text-dim">{empty}</p>}
        <div className="absolute bottom-0 left-0 flex flex-col divide-y divide-line overflow-hidden rounded-box border border-line bg-raised">
          <button className={tool} aria-label="Aproximar" title="Aproximar" onClick={() => view.current?.zoomBy(1.6)}>
            <Icon name="plus" glow="accent" />
          </button>
          <button className={tool} aria-label="Afastar" title="Afastar" onClick={() => view.current?.zoomBy(1 / 1.6)}>
            <Icon name="minus" glow="accent" />
          </button>
          <button className={tool} aria-label="Ver tudo" title="Ver tudo" onClick={() => view.current?.fit()}>
            <Icon name="fit" glow="accent" />
          </button>
          <button className={tool} aria-label={moving ? "Pausar os impulsos" : "Ligar os impulsos"} title={moving ? "Pausar os impulsos" : "Ligar os impulsos"} onClick={() => setMoving(!moving)}>
            <Icon name={moving ? "pause" : "play"} glow="accent" />
          </button>
          <button className={tool} aria-label={big ? "Voltar ao painel" : "Tela cheia"} title={big ? "Voltar ao painel" : "Tela cheia"} onClick={() => setBig(!big)}>
            <Icon name={big ? "shrink" : "expand"} glow="accent" />
          </button>
        </div>
        {data?.nodes[chosen ?? -1] && details(chosen!, setChosen)}
      </div>

      <ul className="mt-3 flex flex-wrap gap-x-5 gap-y-1 border-t border-line pt-3 text-xs">
        {legend.map((l) => (
          <li key={l.text} className="flex items-center gap-2">
            <span className="size-2.5 shrink-0 rounded-full" style={{ background: l.color }} />
            {l.text}
          </li>
        ))}
      </ul>
    </section>
  );
}
