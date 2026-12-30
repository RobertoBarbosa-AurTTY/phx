import { type Architecture, type Card, DOCS, type Doc, type Place, change } from "@/lib/architecture";
import { CodeEditor } from "../chat/code-editor";
import { Icon } from "../icons";
import { FLOAT, Logo } from "./canvas";
import { CloseButton } from "./spec";
import type { useDocs } from "./use-docs";

/** What is open: a document of the project, or of the part `of`. */
export interface Opened {
  doc: Doc["name"];
  of?: string;
}
interface Props {
  opened: Opened;
  onOpen: (to?: Opened) => void;
  architecture?: Architecture;
  onChange: (doc: Architecture, tag?: string) => void;
  docs: ReturnType<typeof useDocs>;
  busy: boolean;
  /** Asks the agent to write it with the user. */
  onAsk: (doc: Doc, of?: Card | Place) => void;
}

/** The PRD, the SPEC and the rules, of the whole project and of each part. */
export function Documents({ opened, onOpen, architecture, onChange, docs, busy, onAsk }: Props) {
  const parts = architecture ? [...architecture.cards, ...architecture.places] : [];
  const of = parts.find((p) => p.id === opened.of);
  const doc = DOCS.find((d) => d.name === opened.doc)!;
  const textOf = (d: Doc, part?: Card | Place) => (part ? (part[d.part] ?? "") : docs.text(d.name));
  const text = textOf(doc, of);
  const write = (to: string) => {
    if (to === text) return;
    if (of && architecture) onChange(change(architecture, of.id, { [doc.part]: to }), `${of.id}.${doc.part}`);
    else docs.edit(doc.name, to);
  };
  const row = (part?: Card | Place) => {
    const count = DOCS.filter((d) => textOf(d, part).trim()).length;
    return (
      <button key={part?.id ?? ""} onClick={() => onOpen({ doc: doc.name, of: part?.id })} aria-current={of?.id === part?.id} className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm hover:bg-selected aria-current:bg-selected aria-current:text-white">
        {part && "kind" in part ? <Logo card={part} small /> : <span className="grid size-7 shrink-0 place-items-center rounded-lg bg-line/60"><Icon name={part ? "server" : "folder"} /></span>}
        <span className="min-w-0 flex-1 truncate">{part?.name ?? "Whole project"}</span>
        {count > 0 && <span title={`${count} of ${DOCS.length} written`} className="text-xs text-green tabular-nums">{count}/{DOCS.length}</span>}
      </button>
    );
  };
  return (
    <section aria-label="Documents" className={`${FLOAT} fixed inset-x-5 top-16 bottom-5 z-30 flex overflow-hidden`}>
      <nav aria-label="Whose documents" className="flex w-60 shrink-0 flex-col gap-0.5 overflow-y-auto border-r border-line p-3">
        {row()}
        {parts.length > 0 && <h2 className="px-2.5 pt-4 pb-1 text-xs font-semibold text-dim">Each part</h2>}
        {parts.map((p) => row(p))}
      </nav>
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex items-center gap-2 border-b border-line px-4 py-3">
          <div role="tablist" className="flex gap-1 rounded-xl bg-bg p-1">
            {DOCS.map((d) => (
              <button key={d.name} role="tab" aria-selected={d === doc} onClick={() => onOpen({ doc: d.name, of: of?.id })} className="flex items-center gap-2 rounded-lg px-3.5 py-1.5 text-sm font-medium text-dim hover:text-white aria-selected:bg-selected aria-selected:text-white">
                {d.label}
                {textOf(d, of).trim() && <span aria-label="written" className="size-1.5 rounded-full bg-green" />}
              </button>
            ))}
          </div>
          <p className="min-w-0 flex-1 truncate px-2 text-xs text-dim">
            <b className="text-text">{of?.name ?? "Whole project"}</b>: {doc.about}
          </p>
          <button disabled={busy} onClick={() => onAsk(doc, of)} title="Asks in the chat; it asks you first what it needs to know" className="flex shrink-0 items-center gap-2 rounded-lg border border-line px-3 py-1.5 text-sm hover:border-accent hover:text-white disabled:opacity-40">
            <Icon name="sparkles" className="text-accent" /> Write it with the AI
          </button>
          <CloseButton onClick={() => onOpen(undefined)} />
        </header>
        {!of && docs.clash(doc.name) && (
          <p role="alert" className="flex gap-4 border-b border-line px-5 py-2 text-sm text-red">
            {doc.path} changed on disk while you were writing.
            <button className="text-accent underline" onClick={() => docs.settle(doc.name, "theirs")}>
              use the one on disk
            </button>
            <button className="text-accent underline" onClick={() => docs.settle(doc.name, "mine")}>
              keep mine
            </button>
          </p>
        )}
        <div className="relative min-h-0 flex-1">
          <CodeEditor key={`${of?.id ?? ""} ${doc.name}`} label={`${doc.label} of ${of?.name ?? "the project"}`} value={text} readOnly={false} onChange={write} onSave={() => void docs.flush()} />
          {!text.trim() && (
            <button onClick={() => write(doc.template)} className="absolute top-20 left-14 rounded-lg border border-line bg-panel px-4 py-2.5 text-sm hover:border-accent hover:text-white">
              Start from a template
            </button>
          )}
        </div>
        <footer className="border-t border-line px-5 py-2 text-xs text-dim">{of ? "Saved with the drawing. The agents get it together with this part." : `Saved in ${doc.path}. The agents read it before they work.`}</footer>
      </div>
    </section>
  );
}
