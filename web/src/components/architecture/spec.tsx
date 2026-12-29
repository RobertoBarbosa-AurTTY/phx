"use client";

import Link from "next/link";
import { type ReactNode, useState } from "react";
import { type Architecture, type Card, type Field, KINDS, PLACE_FIELDS, type Place, addLink, addPlace, change, choose, fieldsOf, isFilled, remove } from "@/lib/architecture";
import { CodeEditor } from "../chat/code-editor";
import { Icon } from "../icons";
import { KIND_ICON } from "./canvas";

export const INPUT = "w-full rounded-md border border-line bg-bg px-2.5 py-1.5 outline-none placeholder:text-dim focus:border-accent";
const LABEL = "mb-1.5 flex items-center gap-2 text-xs font-medium text-dim";
const HEAD = "text-[0.65rem] font-bold tracking-wide text-dim uppercase";
const SMALL = "text-xs text-accent hover:underline disabled:opacity-40";
const OTHER = "\0other";
/** Few options read better as a row of buttons than as a dropdown. */
const SEGMENTED = 4;

interface Props {
  doc: Architecture;
  of: Card | Place;
  onChange: (doc: Architecture, tag?: string) => void;
  onSelect: (id?: string) => void;
  /** What only a web app has: its screens. */
  screens?: ReactNode;
  onSend: () => void;
}

/** Everything that was decided about one card or place. */
export function SpecPanel({ doc, of, onChange, onSelect, screens, onSend }: Props) {
  const card = "kind" in of ? of : undefined;
  const fields = card ? fieldsOf(card.kind) : PLACE_FIELDS;
  const links = doc.links.filter((l) => l.from === of.id || l.to === of.id);
  const others = doc.cards.filter((c) => c.id !== of.id && !links.some((l) => l.from === c.id || l.to === c.id));
  const name = (id: string) => doc.cards.find((c) => c.id === id)?.name ?? id;
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto p-5">
      <header className="flex flex-col gap-2.5">
        <div className="flex items-center gap-2.5">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-raised text-accent">
            <Icon name={card ? KIND_ICON[card.kind] : "server"} className="size-5" />
          </span>
          <div className="min-w-0 flex-1">
            <span className="block text-[0.7rem] font-bold tracking-wide text-dim uppercase">{card ? KINDS[card.kind].label : "Where it runs"}</span>
            <input value={of.name} maxLength={40} aria-label="Name" onChange={(e) => onChange(change(doc, of.id, { name: e.target.value }), `${of.id}.name`)} className="-ml-1 w-full rounded border border-transparent bg-transparent px-1 py-0.5 text-lg font-bold text-white outline-none hover:border-line focus:border-accent focus:bg-bg" />
          </div>
          <button onClick={() => (onChange(remove(doc, of.id)), onSelect(undefined))} aria-label={`Remove ${of.name}`} title="Remove (Delete)" className="group shrink-0 rounded-md p-1.5 hover:bg-selected">
            <Icon name="trash" glow="red" />
          </button>
        </div>
        {of.suggested.length > 0 && (
          <p className="flex items-center justify-between rounded-md border border-blue/30 bg-blue/10 px-2.5 py-1.5 text-xs text-blue">
            <span className="flex items-center gap-1.5">
              <Icon name="sparkles" className="size-3.5" /> {of.suggested.length} suggested by the AI — review them
            </span>
            <button className="font-medium hover:underline" onClick={() => onChange(change(doc, of.id, { suggested: [] }))}>
              keep all
            </button>
          </p>
        )}
      </header>

      <section className="flex flex-col gap-4" aria-label="Choices">
        {fields.map((f) => (
          <Choice key={f.key} field={f} value={of.spec[f.key]} suggested={of.suggested.includes(f.key)} onChange={(v) => onChange(choose(doc, of, f.key, v), `${of.id}.${f.key}`)} onKeep={() => onChange(change(doc, of.id, { suggested: of.suggested.filter((k) => k !== f.key) }))} />
        ))}
        {card && card.kind !== "service" && (
          <label className="block">
            <span className={LABEL}>
              <Icon name="server" className="size-3.5" /> Runs in
            </span>
            <select
              className={INPUT}
              value={card.place ?? ""}
              onChange={(e) => {
                if (e.target.value !== OTHER) return onChange(change<Card>(doc, card.id, { place: e.target.value || undefined }));
                const made = addPlace(doc);
                onChange(change<Card>(made.doc, card.id, { place: made.id }));
                onSelect(made.id);
              }}
            >
              <option value="">not decided</option>
              {doc.places.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
              <option value={OTHER}>+ a new place</option>
            </select>
          </label>
        )}
      </section>

      {card && (
        <section aria-label="Links">
          <h3 className={`mb-2.5 ${HEAD}`}>Links {links.length > 0 && <span className="text-dim/70">· {links.length}</span>}</h3>
          <div className="flex flex-col gap-2">
            {links.map((l) => {
              const out = l.from === of.id;
              return (
                <div key={`${l.from}>${l.to}`} className="flex items-center gap-2 rounded-md border border-line bg-bg px-2 py-1.5">
                  <button className="flex shrink-0 items-center gap-1 text-xs font-medium text-blue hover:underline" onClick={() => onSelect(out ? l.to : l.from)} title={out ? "This part calls it" : "It calls this part"}>
                    <Icon name={out ? "next" : "prev"} className="size-3.5" /> {name(out ? l.to : l.from)}
                  </button>
                  <input value={l.label} maxLength={60} placeholder="what passes here" aria-label={`What passes between ${name(l.from)} and ${name(l.to)}`} onChange={(e) => onChange({ ...doc, links: doc.links.map((x) => (x === l ? { ...x, label: e.target.value } : x)) }, `${l.from}>${l.to}`)} className="min-w-0 flex-1 bg-transparent text-xs outline-none placeholder:text-dim" />
                  <button onClick={() => onChange({ ...doc, links: doc.links.filter((x) => x !== l) })} aria-label={`Remove the link between ${name(l.from)} and ${name(l.to)}`} className="group shrink-0 rounded p-0.5 hover:bg-selected">
                    <Icon name="close" glow="red" className="size-3.5" />
                  </button>
                </div>
              );
            })}
            {others.length > 0 && (
              <select value="" aria-label="Link to" className={`${INPUT} text-xs text-dim`} onChange={(e) => onChange(addLink(doc, of.id, e.target.value))}>
                <option value="">+ link to another part…</option>
                {others.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            )}
            {!links.length && !others.length && <p className="text-xs text-dim">Add another part to connect it to this one.</p>}
          </div>
        </section>
      )}

      <section className="flex min-h-60 flex-1 flex-col" aria-label="Spec">
        <h3 className={`mb-2.5 ${HEAD}`}>Notes · your words, Markdown</h3>
        <div className="min-h-0 flex-1 overflow-hidden rounded-md border border-line">
          <CodeEditor key={of.id} label={`Spec of ${of.name}`} value={of.notes} readOnly={false} autoFocus={false} onChange={(notes) => notes !== of.notes && onChange(change(doc, of.id, { notes }), `${of.id}.notes`)} onSave={() => {}} />
        </div>
      </section>

      {screens}
      {card && (
        <button onClick={onSend} className="flex items-center justify-center gap-2 rounded-md border border-line px-3 py-2 font-medium hover:border-accent hover:bg-selected hover:text-white">
          <Icon name="send" className="size-4" /> Build just this part in the chat
        </button>
      )}
    </div>
  );
}

function Choice({ field: f, value, suggested, onChange, onKeep }: { field: Field; value?: string | string[]; suggested: boolean; onChange: (v: string | string[]) => void; onKeep: () => void }) {
  const text = typeof value === "string" ? value : "";
  const [typing, setTyping] = useState(false);
  const own = typing || (!!text && !f.options.includes(text));
  const title = (
    <span className={LABEL}>
      {f.label}
      {f.needed && !isFilled(value) && <span className="rounded-sm bg-yellow/15 px-1 text-[0.65rem] font-bold tracking-wide text-yellow uppercase">to decide</span>}
      {suggested && (
        <button onClick={onKeep} title={`Keep the AI's suggestion for ${f.label}`} className="ml-auto flex items-center gap-1 text-blue hover:underline">
          <Icon name="sparkles" className="size-3" /> keep
        </button>
      )}
    </span>
  );

  // Several at once: toggle chips.
  if (f.many) {
    const list = Array.isArray(value) ? value : [];
    return (
      <fieldset className="min-w-0">
        <legend className="contents">{title}</legend>
        <div className="flex flex-wrap gap-1.5">
          {f.options.map((o) => (
            <button key={o} aria-pressed={list.includes(o)} onClick={() => onChange(f.options.filter((x) => (x === o ? !list.includes(o) : list.includes(x))))} className="rounded-full border border-line px-3 py-1 text-xs hover:border-accent aria-pressed:border-accent aria-pressed:bg-accent/15 aria-pressed:font-medium aria-pressed:text-white">
              {o}
            </button>
          ))}
        </div>
      </fieldset>
    );
  }

  // Few, short options: a row of segmented buttons, plus "other" to type a value of your own.
  // Long options (whole sentences) stay a dropdown, where they read better and do not wrap badly.
  if (f.options.length <= SEGMENTED && f.options.every((o) => o.length <= 16)) {
    return (
      <fieldset className="min-w-0">
        <legend className="contents">{title}</legend>
        <div className="flex flex-wrap gap-1.5">
          {f.options.map((o) => (
            <button key={o} aria-pressed={!own && text === o} onClick={() => (setTyping(false), onChange(o))} className="rounded-md border border-line px-3 py-1.5 text-sm hover:border-accent aria-pressed:border-accent aria-pressed:bg-accent/15 aria-pressed:font-medium aria-pressed:text-white">
              {o}
            </button>
          ))}
          <button aria-pressed={own} onClick={() => (setTyping(true), onChange(""))} title="Type your own" className="rounded-md border border-line px-3 py-1.5 text-sm text-dim hover:border-accent aria-pressed:border-accent aria-pressed:bg-accent/15 aria-pressed:text-white">
            other…
          </button>
        </div>
        {own && <input autoFocus={typing} value={text} maxLength={200} aria-label={`${f.label}, in your words`} placeholder="in your words" onChange={(e) => onChange(e.target.value)} className={`${INPUT} mt-1.5`} />}
      </fieldset>
    );
  }

  // Many options: a dropdown, with "other" to type one.
  return (
    <div className="min-w-0">
      <label className="block">
        {title}
        <select
          className={INPUT}
          value={own ? OTHER : text}
          onChange={(e) => {
            const other = e.target.value === OTHER;
            setTyping(other);
            onChange(other ? "" : e.target.value);
          }}
        >
          <option value="">not decided</option>
          {f.options.map((o) => (
            <option key={o}>{o}</option>
          ))}
          <option value={OTHER}>other…</option>
        </select>
      </label>
      {own && <input autoFocus={typing} value={text} maxLength={200} aria-label={`${f.label}, in your words`} placeholder="in your words" onChange={(e) => onChange(e.target.value)} className={`${INPUT} mt-1.5`} />}
    </div>
  );
}

/** With nothing picked: the project itself, and what is left to decide. */
export function ProjectPanel({ doc, open, onChange, onSelect }: { doc: Architecture; open: { about: string; text: string }[]; onChange: Props["onChange"]; onSelect: Props["onSelect"] }) {
  const about = (id: string) => [...doc.cards, ...doc.places].find((x) => x.id === id)?.name ?? id;
  const empties = doc.places.filter((p) => !doc.cards.some((c) => c.place === p.id));
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto p-5">
      <header className="flex flex-col gap-2">
        <span className={HEAD}>Project</span>
        <input value={doc.name} maxLength={60} aria-label="Name of the project" onChange={(e) => onChange({ ...doc, name: e.target.value }, "name")} className="-ml-1 w-full rounded border border-transparent bg-transparent px-1 py-0.5 text-xl font-bold text-white outline-none hover:border-line focus:border-accent focus:bg-bg" />
        <textarea value={doc.summary} maxLength={300} rows={3} aria-label="What it is" placeholder="What it is, in one or two sentences" onChange={(e) => onChange({ ...doc, summary: e.target.value }, "summary")} className={`${INPUT} resize-none`} />
      </header>
      <section aria-label="To decide">
        <h3 className={`mb-2.5 flex items-center gap-2 ${HEAD}`}>
          To decide
          <span className={`rounded-full px-1.5 text-[0.65rem] ${open.length ? "bg-yellow/15 text-yellow" : "bg-green/15 text-green"}`}>{open.length}</span>
        </h3>
        {!open.length && <p className="text-sm text-green">{doc.cards.length ? "Everything the AI needs is decided." : "Nothing yet — add a part to start."}</p>}
        <ul className="flex flex-col gap-1">
          {open.map((q) => (
            <li key={q.about + q.text}>
              <button onClick={() => onSelect(q.about)} className="w-full rounded-md border border-transparent px-2.5 py-1.5 text-left hover:border-line hover:bg-selected">
                <b className="block text-sm text-white">{about(q.about)}</b>
                <span className="text-xs text-dim">{q.text}</span>
              </button>
            </li>
          ))}
        </ul>
      </section>
      {empties.length > 0 && (
        <section aria-label="Empty places">
          <h3 className={`mb-2.5 ${HEAD}`}>Places with nothing in them</h3>
          <div className="flex flex-wrap gap-2">
            {empties.map((p) => (
              <button key={p.id} onClick={() => onSelect(p.id)} className="rounded-full border border-line px-3 py-1 text-xs text-blue hover:border-accent">
                {p.name}
              </button>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}

export function ScreensPart({ there, busy, onAsk }: { there: boolean; busy: boolean; onAsk: () => void }) {
  return there ? (
    <Link href="/studio?app" className="flex items-center justify-center gap-2 rounded-md border border-line px-3 py-2 hover:border-accent hover:bg-selected hover:text-white">
      <Icon name="window" className="size-4" /> Open its screens in the studio
    </Link>
  ) : (
    <button disabled={busy} onClick={onAsk} className="flex items-center justify-center gap-2 rounded-md border border-line px-3 py-2 hover:border-accent hover:bg-selected hover:text-white disabled:opacity-40">
      <Icon name="sparkles" className="size-4" /> Ask the AI to draw its screens
    </button>
  );
}
