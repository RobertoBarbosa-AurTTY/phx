"use client";

import { type ReactNode, useEffect, useRef, useState } from "react";
import { EFFORTS } from "@/lib/commands";
import type { AppInfo, Ask, Overlay, TicketRow } from "@/lib/engine";
import { getMeta, setMeta, splitFile, withBody } from "@/lib/frontmatter";
import { EscClose } from "../esc-close";
import { Icon } from "../icons";
import type { DoAsk } from "./blocks";
import { CodeEditor } from "./code-editor";
import { Prose } from "./markdown";

type Of<K extends Overlay["kind"]> = Extract<Overlay, { kind: K }>;
interface Props {
  overlay: Overlay;
  app: AppInfo;
  model: string;
  tickets: TicketRow[];
  /** Ticket to start on, when one was clicked. */
  ticket?: number;
  ask: DoAsk;
}
const main = "rounded bg-accent px-3.5 py-1 font-bold text-bg disabled:bg-selected disabled:text-dim";
const other = "rounded bg-selected px-3.5 py-1 hover:bg-line";
const field = "w-full rounded-box border border-line bg-bg px-3 py-2 text-white outline-none focus:border-accent";

/** What phx has open over the chat: the same boxes as in the terminal. */
export function OverlayPanel({ overlay: o, app, model, tickets, ticket, ask }: Props) {
  switch (o.kind) {
    case "prompt":
      return <Prompt key={o.title} o={o} ask={ask} />;
    case "file":
      return <FileEditor key={o.label} o={o} ask={ask} />;
    case "models":
      return (
        <Box title="models" hint="only this tab changes">
          <List
            items={app.models.map((m) => ({ key: m.id, head: m.label, tail: m.unavailable ?? (m.id === model ? "● in use" : m.group), tone: m.unavailable ? "text-yellow" : m.id === model ? "text-green" : "text-dim", text: m.detail }))}
            start={app.models.findIndex((m) => m.id === model)}
            onUse={(i) => ask({ do: "model", index: i })}
          />
        </Box>
      );
    case "tickets":
      return <Tickets key={String(o.all)} all={o.all} list={tickets} start={ticket} ask={ask} />;
    case "flows":
      return <Flows o={o} ask={ask} />;
    case "notes":
      return (
        <Box title="notes">
          <List items={o.list.map((n, i) => ({ key: String(i), head: n.title }))} onUse={(index) => ask({ do: "note", index })} empty="No notes yet." />
          <button className={`${main} mt-4`} onClick={() => ask({ do: "note", index: -1 })}>
            New note
          </button>
        </Box>
      );
    case "usage":
      return (
        <Box title="plan usage">
          {o.error ? <p role="alert" className="text-red">{o.error}</p> : o.text ? <pre className="whitespace-pre-wrap">{o.text}</pre> : <p role="status" className="py-10 text-center text-dim">asking Claude Code…</p>}
        </Box>
      );
    case "report":
      return (
        <Box title={o.title} hint="only for you: it does not enter the conversation">
          {o.text ? (
            <div className="overflow-x-auto [&_:is(td,th):not(:last-child)]:whitespace-nowrap">
              <Prose text={o.text} />
            </div>
          ) : (
            <p role="status" className="py-10 text-center text-dim">reading…</p>
          )}
        </Box>
      );
  }
  return null;
}

function Box({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="p-6">
      <div className="mb-4 flex items-baseline gap-3">
        <h2 className="min-w-0 truncate text-lg font-bold text-accent">{title}</h2>
        {hint && <span className="text-xs text-dim">{hint}</span>}
        <EscClose className="ml-auto" />
      </div>
      {children}
    </div>
  );
}

interface Item {
  key: string;
  head: string;
  tail?: string;
  tone?: string;
  text?: string;
}
/** Arrows mark, Enter or a double click uses. */
function List({ items, start = 0, onUse, onMark, empty = "Nothing here." }: { items: Item[]; start?: number; onUse: (i: number) => void; onMark?: (i: number) => void; empty?: string }) {
  const [at, setAt] = useState(Math.max(0, start));
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => list.current?.focus(), []);
  const now = Math.min(at, items.length - 1);
  const mark = (i: number) => {
    setAt(i);
    onMark?.(i);
    list.current?.children[i]?.scrollIntoView({ block: "nearest" });
  };
  if (!items.length) return <p className="py-6 text-dim">{empty}</p>;
  return (
    <div
      ref={list}
      role="listbox"
      tabIndex={0}
      aria-label="Options"
      aria-activedescendant={`item-${items[now]!.key}`}
      onKeyDown={(e) => {
        const to = { ArrowDown: now + 1, ArrowUp: now - 1, Home: 0, End: items.length - 1 }[e.key];
        if (to !== undefined) mark(Math.min(items.length - 1, Math.max(0, to)));
        else if (e.key === "Enter") onUse(now);
        else return;
        e.preventDefault();
      }}
      className="max-h-[45dvh] space-y-0.5 overflow-y-auto outline-none"
    >
      {items.map((x, i) => (
        <div key={x.key} id={`item-${x.key}`} role="option" aria-selected={i === now} onClick={() => mark(i)} onDoubleClick={() => onUse(i)} className="flex cursor-pointer items-baseline gap-3 rounded px-2.5 py-1.5 hover:bg-raised aria-selected:bg-selected">
          <span className="max-w-[60%] shrink-0 truncate font-bold text-white">{x.head}</span>
          <span className="min-w-0 flex-1 truncate text-dim">{x.text}</span>
          {x.tail && <span className={`shrink-0 text-xs ${x.tone ?? "text-dim"}`}>{x.tail}</span>}
        </div>
      ))}
    </div>
  );
}

function Prompt({ o, ask }: { o: Of<"prompt">; ask: DoAsk }) {
  const [text, setText] = useState(o.value);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);
  return (
    <Box title={o.title}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          ask({ do: "answer", text });
        }}
      >
        <input ref={input} type={o.secret ? "password" : "text"} autoComplete="off" spellCheck={false} value={text} onChange={(e) => setText(e.target.value)} aria-label={o.title} className={field} />
        <p role="status" className="mt-2 min-h-5 text-yellow">
          {o.error}
        </p>
        <button className={main}>OK</button>
      </form>
    </Box>
  );
}

function FileEditor({ o, ask }: { o: Of<"file">; ask: DoAsk }) {
  const [text, setText] = useState(o.text);
  const [sure, setSure] = useState(false);
  const [whole, setWhole] = useState(false);
  const [cursor, setCursor] = useState({ line: 1, lines: 1 });
  const inBody = !!o.agent && !whole;
  const saved = useRef(o.text);
  // phx changed the text itself (saved it, or fixed the writing): it is the one to show.
  useEffect(() => {
    setText(o.text);
  }, [o.text]);
  const dirty = text !== saved.current;
  const save = () => {
    saved.current = text;
    ask({ do: "file", what: "save", text });
  };
  const close = () => {
    if (dirty && !sure) return setSure(true);
    ask({ do: "file", what: "close", text });
  };
  const box = useRef<HTMLDivElement>(null);
  const leave = useRef(close);
  leave.current = close;
  // Esc on a dialog closes it by itself: here it first asks about what was not saved.
  useEffect(() => {
    const dialog = box.current?.closest("dialog");
    const cancel = (e: Event) => {
      e.preventDefault();
      leave.current();
    };
    dialog?.addEventListener("cancel", cancel);
    return () => dialog?.removeEventListener("cancel", cancel);
  }, []);
  const name = o.agent ? getMeta(text, "name").trim() : "";
  const model = o.agent ? getMeta(text, "model").trim() : "";
  const effort = getMeta(text, "effort").trim();
  const edit = (next: string) => {
    setText(next);
    setSure(false);
  };
  const warning = o.error ?? (sure ? "There are changes not saved. Close again to throw them away." : "");
  return (
    <div
      ref={box}
      className="flex h-[min(50rem,88dvh)] flex-col"
      onKeyDown={(e) => {
        // The editor has its own Ctrl S; this one is for the fields.
        if (e.defaultPrevented || !(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "s") return;
        e.preventDefault();
        if (dirty && !o.busy) save();
      }}
    >
      <header className="flex items-center gap-3 border-b border-line px-5 py-3.5">
        <h2 className="min-w-0 truncate font-bold text-white">{name || o.label}</h2>
        {name && <span className="min-w-0 truncate text-xs text-dim">{o.label}</span>}
        {dirty && (
          <span className="ml-auto flex shrink-0 items-center gap-2 text-xs text-yellow">
            <span aria-hidden className="size-2 rounded-full bg-yellow" /> not saved
          </span>
        )}
        <button aria-label="Close" onClick={close} className={`${dirty ? "" : "ml-auto"} size-7 shrink-0 rounded bg-raised text-dim hover:bg-selected hover:text-text`}>
          ×
        </button>
      </header>

      {o.agent && (
        <>
          {!whole && (
            <div className="grid gap-4 border-b border-line px-5 py-4 sm:grid-cols-[1fr_18rem]">
              <label className="block text-xs text-dim">
                Name
                <input value={getMeta(text, "name")} readOnly={o.busy} autoComplete="off" spellCheck={false} onChange={(e) => edit(setMeta(text, "name", e.target.value))} className={`${field} mt-2 text-sm`} />
              </label>
              <div role="group" aria-labelledby="effort-label" className="text-xs text-dim">
                <span id="effort-label">Effort</span>
                <div className="mt-2 flex gap-1 rounded-box border border-line bg-bg p-1 text-sm">
                  {EFFORTS.map((e) => (
                    <button
                      key={e}
                      aria-pressed={e === effort}
                      title={e === effort ? "Click again to leave the effort as it is in the tab" : undefined}
                      onClick={() => edit(setMeta(text, "effort", e === effort ? undefined : e))}
                      className="flex-1 rounded py-1 hover:text-text aria-pressed:bg-selected aria-pressed:font-bold aria-pressed:text-yellow"
                    >
                      {e}
                    </button>
                  ))}
                </div>
              </div>
              <label className="block text-xs text-dim sm:col-span-2">
                Description
                <input value={getMeta(text, "description")} readOnly={o.busy} autoComplete="off" spellCheck={false} onChange={(e) => edit(setMeta(text, "description", e.target.value))} className={`${field} mt-2 text-sm`} />
              </label>
            </div>
          )}
          <div className="flex items-center border-b border-line px-5 py-2.5">
            <h3 className="text-sm font-bold text-white">{whole ? "Whole file" : "Instructions"}</h3>
            <button aria-pressed={whole} title="Show the whole .md, with its frontmatter" onClick={() => setWhole(!whole)} className="ml-auto rounded px-2 py-0.5 text-xs text-dim hover:bg-selected hover:text-text aria-pressed:bg-selected aria-pressed:text-yellow">
              Markdown
            </button>
          </div>
        </>
      )}

      <div className="min-h-0 flex-1 bg-bg">
        {/* The key gives each view its own undo: one must not bring back the text of the other. */}
        <CodeEditor
          key={String(whole)}
          value={inBody ? splitFile(text).body : text}
          label={o.label}
          readOnly={!!o.busy}
          onChange={(next) => edit(inBody ? withBody(text, next) : next)}
          onSave={save}
          onCursor={(line, lines) => setCursor({ line, lines })}
        />
      </div>

      <footer className="flex flex-wrap items-center gap-2 border-t border-line px-5 py-3 text-sm">
        <p role="status" className={`min-w-0 flex-1 text-xs ${warning ? "text-yellow" : "text-dim"}`}>
          {warning || `Ln ${cursor.line} · ${cursor.lines} lines${model ? ` · model ${model}` : ""}`}
        </p>
        {o.note && (
          <button className={other} disabled={o.busy} onClick={() => ask({ do: "file", what: "fix", text })}>
            {o.busy ? "fixing…" : "Fix the writing"}
          </button>
        )}
        {o.canRestore && (
          <button className={other} onClick={() => ask({ do: "file", what: "restore", text })}>
            Back to mine
          </button>
        )}
        <button className={`${other} ${sure ? "text-red" : ""}`} onClick={close}>
          {sure ? "Close without saving" : "Close"} <kbd className="ml-1 text-xs opacity-60">Esc</kbd>
        </button>
        <button className={main} onClick={save} disabled={!dirty || o.busy}>
          Save <kbd className="ml-1 text-xs font-normal opacity-70">Ctrl S</kbd>
        </button>
      </footer>
    </div>
  );
}

function Tickets({ all, list, start, ask }: { all: boolean; list: TicketRow[]; start?: number; ask: DoAsk }) {
  const shown = list.filter((t) => (t.status === "open") !== all);
  const first = Math.max(0, shown.findIndex((t) => t.id === start));
  const [at, setAt] = useState(first);
  const t = shown[Math.min(at, shown.length - 1)];
  const to = (what: Extract<Ask, { do: "ticket" }>["to"]) => ask({ do: "ticket", id: t?.id ?? 0, to: what });
  return (
    <Box title="tickets">
      <div className="mb-3 flex gap-1">
        {[false, true].map((history) => (
          <button key={String(history)} aria-pressed={history === all} onClick={() => ask({ do: "action", id: history ? "tickets:all" : "tickets" })} className="rounded px-3 py-1 text-dim hover:bg-raised aria-pressed:bg-selected aria-pressed:font-bold aria-pressed:text-white">
            {history ? "history" : "open"} {list.filter((x) => (x.status === "open") !== history).length}
          </button>
        ))}
        <button className={`${other} ml-auto`} onClick={() => to("new")}>
          New ticket
        </button>
      </div>
      <List
        items={shown.map((x) => ({ key: String(x.id), head: `#${x.id} ${x.title}`, text: x.scope, tail: x.duration ?? (x.status === "open" ? x.opened : x.status), tone: x.status === "done" ? "text-green" : "text-dim" }))}
        start={first}
        onMark={setAt}
        onUse={() => to("edit")}
        empty={all ? "No done or cancelled tickets in this project yet." : "No open tickets. The agent opens one when you ask for a piece of work."}
      />
      {t && (
        <section aria-label={t.title} className="mt-4 rounded-box border border-line bg-raised p-4">
          <h3 className="font-bold break-words text-white">
            #{t.id} {t.title}
          </h3>
          {t.scope && <p className="mt-1 break-words">{t.scope}</p>}
          {t.result && <p className="mt-1 break-words text-green">{t.result}</p>}
          <p className="mt-2 text-xs text-dim">
            opened {t.opened}
            {t.closed && ` · ${t.status} ${t.closed}`}
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            {t.status === "open" ? (
              <>
                <button className={main} onClick={() => to("done")}>
                  Done
                </button>
                <button className={other} onClick={() => to("cancelled")}>
                  Cancel it
                </button>
              </>
            ) : (
              <button className={other} onClick={() => to("open")}>
                Reopen
              </button>
            )}
            <button className={other} onClick={() => to("edit")}>
              Edit the note
            </button>
          </div>
        </section>
      )}
    </Box>
  );
}

function Flows({ o, ask }: { o: Of<"flows">; ask: DoAsk }) {
  const [at, setAt] = useState(0);
  const f = o.list[Math.min(at, o.list.length - 1)];
  const act = (id: string) => ask({ do: "action", id });
  return (
    <Box title="flows">
      <List items={o.list.map((x) => ({ key: x.path, head: x.name, text: x.description, tail: x.trigger }))} onMark={setAt} onUse={(i) => act(o.list[i]!.runs ? `flowrun:${i}` : `flowedit:${i}`)} empty="No flows yet." />
      {f && (
        <section aria-label={f.name} className="mt-4 rounded-box border border-line bg-raised p-4">
          <p className="text-xs text-yellow">{f.trigger}</p>
          {f.steps.length > 0 && f.runs ? (
            <ol className="mt-2 space-y-0.5">
              {f.steps.map((s, i) => (
                <li key={i} className={s.shell ? "" : "italic"}>
                  <span className={s.shell ? "text-yellow" : "text-dim"}>{s.shell ? "$" : "›"}</span> {s.text}
                </li>
              ))}
            </ol>
          ) : (
            <p className="mt-2 max-h-40 overflow-y-auto whitespace-pre-wrap">{f.body}</p>
          )}
          <p className="mt-2 text-xs break-all text-dim">{f.path}</p>
        </section>
      )}
      <div className="mt-4 flex gap-2">
        {f?.runs && (
          <button className={main} onClick={() => act(`flowrun:${at}`)}>
            Run now
          </button>
        )}
        {f && (
          <button className={other} onClick={() => act(`flowedit:${at}`)}>
            Edit
          </button>
        )}
        <button className={`${other} ml-auto flex items-center gap-1.5`} onClick={() => act("flownew")}>
          <Icon name="plus" className="size-3.5" /> New flow
        </button>
      </div>
    </Box>
  );
}
