import { useState } from "react";
import { deleteMemory, messageOf, openMemory, saveMemory } from "@/lib/api";
import type { Graph } from "@/lib/graph";
import { Sheet } from "./details";
import { NoteDialog, type NoteSheet } from "./learned";

const BUTTON = "rounded border border-line px-2.5 py-0.5 hover:bg-line";

/** A rule the user taught, in the map of knowledge: where it holds, and the way to correct it or throw it away. */
export function RuleDetails({ data, id, onOpen, onChange }: { data: Graph; id: number; onOpen: (id: number | undefined) => void; onChange: () => void }) {
  const n = data.nodes[id]!;
  const [sheet, setSheet] = useState<NoteSheet>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  const open = async (mode: NoteSheet["mode"]) => {
    setError(undefined);
    try {
      setSheet({ mode, path: n.path!, title: "Regra", ...(await openMemory(n.path!)) });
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
    // Its place in the list may be another one now.
    onOpen(undefined);
    onChange();
  };

  return (
    <Sheet title={n.depth ? "Regra" : n.title} onClose={() => onOpen(undefined)}>
      {n.scope && <p className="mt-1 text-dim">vale {n.scope.startsWith("todos") ? `em ${n.scope}` : n.scope}</p>}
      <p className="mt-2 border-l-2 border-line pl-2 break-words text-text">{n.text}</p>
      {n.path && (
        <div className="mt-3 flex gap-1.5">
          <button className={BUTTON} onClick={() => void open("edit")}>
            corrigir
          </button>
          <button className={`${BUTTON} text-red`} onClick={() => void open("delete")}>
            apagar
          </button>
        </div>
      )}
      {error && !sheet && (
        <p role="alert" className="mt-2 text-red">
          {error}
        </p>
      )}
      {sheet && <NoteDialog sheet={sheet} busy={busy} error={error} onText={(text) => setSheet({ ...sheet, text })} onApply={() => void apply()} onClose={() => (setSheet(undefined), setError(undefined))} />}
    </Sheet>
  );
}
