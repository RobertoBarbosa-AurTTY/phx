import { deleteMemory, map, messageOf, openMemory, saveMemory } from "@/lib/api";
import { useCallback, useEffect, useRef, useState } from "react";
import type { MemoryMapData, MemoryNode } from "@/lib/graph";
import { CodeEditor } from "../chat/code-editor";
import { MEMORY_TYPE } from "./details";

const FILTERS = ["learned", "unlisted", "talks"] as const;
type Filter = (typeof FILTERS)[number];
/** phx writes these again by itself: they are read, not corrected. */
const ofPhx = (n: MemoryNode) => n.type === "estado" || n.type === "conversa";
const SHOWS: Record<Filter, (n: MemoryNode) => boolean> = {
  learned: (n) => !ofPhx(n),
  unlisted: (n) => n.listed === false && !ofPhx(n),
  talks: ofPhx,
};
const NAMES: Record<Filter, string> = { learned: "aprendizados", unlisted: "fora do índice", talks: "conversas" };

function when(changed: number) {
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(changed).setHours(0, 0, 0, 0)) / 86_400_000);
  return days <= 0 ? "hoje" : days === 1 ? "ontem" : `há ${days} dias`;
}

type Mode = "read" | "edit" | "delete";
export interface NoteSheet {
  mode: Mode;
  path: string;
  title: string;
  text: string;
  changed: number;
}

const BUTTON = "rounded border border-line px-2.5 py-0.5 hover:bg-line disabled:opacity-50";

/** What was learned, newest first: each one can be read, corrected or thrown away. */
export function Learned({ version, onChange }: { version: number; onChange: () => void }) {
  const [data, setData] = useState<MemoryMapData>();
  const [filter, setFilter] = useState<Filter>("learned");
  const [picked, setPicked] = useState<string>();
  const [sheet, setSheet] = useState<NoteSheet>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      setData(await map("memory"));
    } catch (e) {
      setError(messageOf(e));
    }
  }, []);
  // Memories are written by the conversations, outside this page: read again on coming back to the window.
  useEffect(() => {
    void load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load, version]);

  const open = async (n: MemoryNode, mode: Mode) => {
    setError(undefined);
    try {
      setSheet({ mode, path: n.path, title: n.title, ...(await openMemory(n.path)) });
    } catch (e) {
      setError(messageOf(e));
    }
  };
  const apply = async () => {
    if (!sheet) return;
    setBusy(true);
    const work = sheet.mode === "delete" ? deleteMemory(sheet.path) : saveMemory(sheet.path, sheet.text, sheet.changed);
    const wrong = await work.then(() => undefined, messageOf);
    setBusy(false);
    setError(wrong);
    if (wrong) return;
    setSheet(undefined);
    onChange();
  };

  const all = data?.nodes.filter((n) => n.depth === 1).sort((a, b) => b.changed! - a.changed!) ?? [];
  const shown = all.filter(SHOWS[filter]);

  return (
    <section aria-labelledby="learned" className="flex h-[36rem] min-w-0 flex-col rounded-box border border-line bg-panel p-4 text-xs xl:h-auto xl:min-h-0">
      <h2 id="learned" className="text-base font-bold text-white">
        Aprendido recentemente
      </h2>
      <p className="mt-0.5 text-dim">o que o Claude passou a saber sobre você e os projetos</p>
      <div role="group" aria-label="O que listar" className="my-2.5 flex flex-wrap gap-1.5">
        {FILTERS.map((f) => (
          <button key={f} aria-pressed={f === filter} onClick={() => setFilter(f)} className={`${BUTTON} text-dim aria-pressed:bg-selected aria-pressed:font-bold aria-pressed:text-white`}>
            {NAMES[f]} {all.filter(SHOWS[f]).length}
          </button>
        ))}
      </div>
      {error && !sheet && (
        <p role="alert" className="mb-2 text-red">
          {error}
        </p>
      )}
      <ul className="min-h-0 flex-1 overflow-y-auto">
        {shown.map((n) => (
          <li key={n.path} className={`rounded ${picked === n.path ? "bg-selected" : "hover:bg-selected/50"}`}>
            <button aria-expanded={picked === n.path} onClick={() => setPicked(picked === n.path ? undefined : n.path)} className="block w-full px-2.5 py-2 text-left">
              <span className="flex items-baseline gap-2">
                <span className="size-2 shrink-0 rounded-full" style={{ background: MEMORY_TYPE[n.type ?? ""]?.color ?? "var(--color-dim)" }} />
                <span className="min-w-0 flex-1 truncate text-white">{n.title}</span>
                <span className="shrink-0 text-dim">{when(n.changed!)}</span>
              </span>
              <span className="block truncate pl-4 text-dim">
                {MEMORY_TYPE[n.type ?? ""]?.text ?? "memória"} · {data!.nodes[n.book]!.title}
                {n.listed === false && <span className="text-yellow"> · fora do índice</span>}
              </span>
            </button>
            {picked === n.path && (
              <div className="pr-2.5 pb-2.5 pl-6">
                {n.text && <p className="line-clamp-3 border-l-2 border-line pl-2 break-words">{n.text}</p>}
                <div className="mt-2 flex gap-1.5">
                  <button className={BUTTON} onClick={() => void open(n, "read")}>
                    abrir
                  </button>
                  {!ofPhx(n) && (
                    <>
                      <button className={BUTTON} onClick={() => void open(n, "edit")}>
                        corrigir
                      </button>
                      <button className={`${BUTTON} text-red`} onClick={() => void open(n, "delete")}>
                        apagar
                      </button>
                    </>
                  )}
                </div>
              </div>
            )}
          </li>
        ))}
      </ul>
      {!data && !error && <p role="status" className="text-dim">lendo as memórias…</p>}
      {data && !shown.length && <p className="text-dim">Nada aqui.</p>}
      {sheet && <NoteDialog sheet={sheet} busy={busy} error={error} onText={(text) => setSheet({ ...sheet, text })} onApply={() => void apply()} onClose={() => (setSheet(undefined), setError(undefined))} />}
    </section>
  );
}

export function NoteDialog({ sheet, busy, error, onText, onApply, onClose }: { sheet: NoteSheet; busy: boolean; error?: string; onText: (t: string) => void; onApply: () => void; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
  }, []);
  return (
    <dialog ref={dialog} aria-labelledby="note-title" onClose={onClose} className="m-auto w-[min(48rem,92vw)] rounded-lg border border-line bg-panel text-text backdrop:bg-black/60">
      <div className="p-5">
        <h2 id="note-title" className="font-bold break-words text-white">
          {sheet.mode === "delete" ? `Apagar "${sheet.title}"?` : sheet.title}
        </h2>
        <p className="mt-1 text-xs break-all text-dim">{sheet.path}</p>
        {sheet.mode === "delete" && <p className="mt-3">O arquivo vai para a lixeira, e as próximas conversas deixam de saber isso.</p>}
        {sheet.mode === "edit" ? (
          <div className="mt-3 h-[50vh] overflow-hidden rounded border border-line text-xs focus-within:border-accent">
            <CodeEditor label="Texto da memória" value={sheet.text} readOnly={busy} onChange={onText} onSave={onApply} />
          </div>
        ) : (
          <pre className="mt-3 max-h-[50vh] overflow-y-auto rounded border border-line bg-bg p-3 text-xs break-words whitespace-pre-wrap">{sheet.text}</pre>
        )}
        {error && (
          <p role="alert" className="mt-2 text-xs text-red">
            {error}
          </p>
        )}
        <div className="mt-4 flex justify-end gap-2">
          <button className="rounded bg-selected px-3 py-1.5 font-bold hover:bg-line" onClick={() => dialog.current?.close()}>
            {sheet.mode === "read" ? "Fechar" : "Cancelar"}
          </button>
          {sheet.mode !== "read" && (
            <button disabled={busy} onClick={onApply} className={`rounded px-3 py-1.5 font-bold text-bg disabled:opacity-50 ${sheet.mode === "delete" ? "bg-red" : "bg-accent"}`}>
              {sheet.mode === "delete" ? "Mandar para a lixeira" : "Salvar"}
            </button>
          )}
        </div>
      </div>
    </dialog>
  );
}
