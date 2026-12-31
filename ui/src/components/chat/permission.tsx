import { useState } from "react";
import type { TabInfo } from "@/lib/engine";
import { DiffView, type DoAsk } from "./blocks";
import { Icon } from "../icons";
import { Prose } from "./markdown";

type Asked = NonNullable<TabInfo["permission"]>;
interface Question {
  question: string;
  header?: string;
  options?: { label: string; description?: string }[];
  multiSelect?: boolean;
}

/** What the agent is waiting for: leave to do something, or an answer. */
export function Permission({ p, tab, ask }: { p: Asked; tab: string; ask: DoAsk }) {
  const base = { do: "permit", tab, requestId: p.requestId } as const;
  const [mine, setMine] = useState(false);
  if (p.judging && !mine)
    return (
      <p role="status" className="mx-auto mb-2 flex w-full items-center gap-2 px-1 text-xs text-dim">
        <Icon name="reviewer" className="size-3.5 text-accent" />
        <span className="min-w-0 truncate">
          the reviewer is judging {p.toolName} {p.description ?? p.editable.split("\n")[0]}
        </span>
        <button onClick={() => setMine(true)} className="ml-auto shrink-0 rounded px-2 py-0.5 hover:bg-selected hover:text-text">
          Answer it myself
        </button>
      </p>
    );
  if (p.toolName === "AskUserQuestion" && Array.isArray(p.input.questions))
    return <Questions list={p.input.questions as Question[]} onAnswer={(answers) => ask({ ...base, choice: "allow", answers })} onSkip={() => ask({ ...base, choice: "deny" })} />;
  return <Leave p={p} onAnswer={(choice, edited) => ask({ ...base, choice, edited })} />;
}

const box = "mx-auto mb-2 max-h-[55dvh] w-full overflow-y-auto rounded-lg border border-yellow/70 bg-panel p-4";

function Leave({ p, onAnswer }: { p: Asked; onAnswer: (choice: "allow" | "always" | "deny", edited?: string) => void }) {
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(p.editable);
  const [sent, setSent] = useState(false);
  const answer = (choice: "allow" | "always" | "deny") => {
    setSent(true);
    // An answer that was refused can be given again.
    setTimeout(() => setSent(false), 2000);
    onAnswer(choice, editing ? text : undefined);
  };
  const plan = p.toolName === "ExitPlanMode" && typeof p.input.plan === "string" ? p.input.plan : undefined;
  return (
    <section role="alertdialog" aria-label={`Permission for ${p.toolName}`} className={box}>
      <h2 className="flex items-center gap-2">
        <Icon name="warning" className="text-yellow" />
        <b className="text-white">{plan ? "Start this plan?" : `Allow ${p.toolName}?`}</b>
        {p.description && <span className="min-w-0 truncate text-dim">{p.description}</span>}
      </h2>
      <div className="mt-3">
        {editing ? (
          <textarea autoFocus value={text} onChange={(e) => setText(e.target.value)} rows={Math.min(14, text.split("\n").length + 1)} aria-label="Edit before allowing" spellCheck={false} className="block w-full resize-y rounded-box border border-accent bg-bg p-2.5 outline-none" />
        ) : plan !== undefined ? (
          <Prose text={plan} />
        ) : p.diff ? (
          <DiffView diff={p.diff} />
        ) : (
          <pre tabIndex={0} className="max-h-60 overflow-auto rounded-box border border-line bg-bg p-2.5 break-words whitespace-pre-wrap">
            {p.editable}
          </pre>
        )}
      </div>
      {p.danger && <p className="mt-2 text-yellow">{p.danger}: asked every time</p>}
      <div className="mt-3 flex flex-wrap gap-2">
        <button disabled={sent} onClick={() => answer("allow")} className="rounded bg-green px-3.5 py-1 font-bold text-bg disabled:opacity-50">
          {editing ? "Allow with my changes" : "Allow"}
        </button>
        {!editing && !plan && !p.danger && (
          <button disabled={sent} onClick={() => answer("always")} title={`${p.toolName} will not ask again in this tab`} className="rounded bg-selected px-3.5 py-1 font-bold hover:bg-line disabled:opacity-50">
            Always allow {p.toolName}
          </button>
        )}
        {!plan && (
          <button onClick={() => setEditing(!editing)} className="rounded bg-selected px-3.5 py-1 hover:bg-line">
            {editing ? "Cancel the edit" : "Edit"}
          </button>
        )}
        <button disabled={sent} onClick={() => answer("deny")} className="ml-auto rounded px-3.5 py-1 font-bold text-red hover:bg-red/15 disabled:opacity-50">
          Deny
        </button>
      </div>
    </section>
  );
}

function Questions({ list, onAnswer, onSkip }: { list: Question[]; onAnswer: (answers: Record<string, string>) => void; onSkip: () => void }) {
  const [picked, setPicked] = useState<Record<number, string[]>>({});
  const [other, setOther] = useState<Record<number, string>>({});
  const answers = list.map((_, i) => [...(picked[i] ?? []), ...(other[i]?.trim() ? [other[i].trim()] : [])]);
  const ready = answers.every((a) => a.length);
  return (
    <form
      aria-label="Questions from the agent"
      className={box}
      onSubmit={(e) => {
        e.preventDefault();
        if (ready) onAnswer(Object.fromEntries(list.map((q, i) => [q.question, answers[i]!.join(", ")])));
      }}
    >
      {list.map((q, i) => (
        <fieldset key={i} className="mb-4">
          <legend className="font-bold text-white">{q.question}</legend>
          <div className="mt-2 space-y-1">
            {q.options?.map((o) => (
              <label key={o.label} className="flex cursor-pointer gap-2.5 rounded border border-line px-3 py-1.5 hover:bg-selected has-checked:border-accent">
                <input
                  type={q.multiSelect ? "checkbox" : "radio"}
                  name={`q${i}`}
                  checked={picked[i]?.includes(o.label) ?? false}
                  onChange={(e) => {
                    setPicked({ ...picked, [i]: q.multiSelect ? (e.target.checked ? [...(picked[i] ?? []), o.label] : (picked[i] ?? []).filter((x) => x !== o.label)) : [o.label] });
                    if (!q.multiSelect) setOther({ ...other, [i]: "" });
                  }}
                  className="mt-1 accent-accent"
                />
                <span className="min-w-0">
                  <span className="font-bold">{o.label}</span>
                  {o.description && <span className="block text-xs text-dim">{o.description}</span>}
                </span>
              </label>
            ))}
            <input
              value={other[i] ?? ""}
              onChange={(e) => {
                setOther({ ...other, [i]: e.target.value });
                if (!q.multiSelect && e.target.value) setPicked({ ...picked, [i]: [] });
              }}
              placeholder="another answer…"
              aria-label={`Another answer to: ${q.question}`}
              className="w-full rounded border border-line bg-bg px-3 py-1.5 outline-none placeholder:text-dim focus:border-accent"
            />
          </div>
        </fieldset>
      ))}
      <div className="flex gap-2">
        <button disabled={!ready} className="rounded bg-accent px-3.5 py-1 font-bold text-bg disabled:bg-selected disabled:text-dim">
          Answer
        </button>
        <button type="button" onClick={onSkip} className="rounded px-3.5 py-1 text-dim hover:bg-selected">
          Skip
        </button>
      </div>
    </form>
  );
}
