import { iconImage } from "@/lib/api";
import { useState } from "react";
import { GROUPS, KINDS, type Kind, brandOf, madeWith, toneOf } from "@/lib/architecture";
import { Icon } from "../icons";
import { FLOAT, KIND_ICON, TONE, onDark } from "./canvas";

/** The parts, by what they are made with: "PostgreSQL" says more than "Database". */
export function Parts({ onAdd }: { onAdd: (kind: Kind, made?: string) => void }) {
  const [group, setGroup] = useState(GROUPS[0]!);
  const [text, setText] = useState("");
  const words = text.trim().toLowerCase();
  const found = (words ? GROUPS.flatMap((g) => g.kinds) : group.kinds).flatMap((kind) => {
    const all = madeWith(kind)?.options ?? [];
    const options = !words || KINDS[kind].label.toLowerCase().includes(words) ? all : all.filter((o) => o.toLowerCase().includes(words));
    return options.length ? [{ kind, options }] : [];
  });
  const first = found[0];
  return (
    <div role="dialog" aria-label="Add a part" className={`${FLOAT} absolute bottom-full left-0 mb-3 flex h-[min(30rem,65vh)] w-full flex-col overflow-hidden`}>
      <label className="flex items-center gap-3 border-b border-line px-5 py-3.5">
        <Icon name="search" className="text-dim" />
        <input
          autoFocus
          value={text}
          maxLength={60}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.nativeEvent.isComposing || !words) return;
            if (first) onAdd(first.kind, first.options[0]);
          }}
          aria-label="Search a technology"
          placeholder="PostgreSQL, Next.js, Stripe, queue…"
          className="min-w-0 flex-1 bg-transparent outline-none placeholder:text-dim"
        />
      </label>
      <div className="flex min-h-0 flex-1">
        {!words && (
          <nav aria-label="Groups" className="flex w-48 shrink-0 flex-col gap-0.5 border-r border-line p-3">
            {GROUPS.map((g) => (
              <button key={g.label} aria-current={g === group} onClick={() => setGroup(g)} className="flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm hover:bg-selected aria-current:bg-selected aria-current:text-white">
                <span className={`size-2 rounded-full bg-current ${TONE[g.tone].split(" ")[1]}`} /> {g.label}
              </button>
            ))}
          </nav>
        )}
        <div key={words ? "" : group.label} className="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto p-5">
          {found.map(({ kind, options }) => (
            <section key={kind} aria-label={KINDS[kind].label}>
              <h2 className="mb-2.5 flex items-center gap-2 text-sm font-semibold text-white">
                <Icon name={KIND_ICON[kind]} className={`size-4 ${TONE[toneOf(kind)].split(" ")[1]}`} /> {KINDS[kind].label}
                <button onClick={() => onAdd(kind)} className="ml-auto text-xs font-normal text-dim hover:text-white hover:underline">
                  decide later
                </button>
              </h2>
              <div className="flex flex-wrap gap-2">
                {options.map((o) => (
                  <button key={o} onClick={() => onAdd(kind, o)} className="flex items-center gap-2 rounded-lg border border-line bg-bg px-3 py-2 text-sm hover:border-accent hover:text-white">
                    <Brand name={o} kind={kind} /> {o}
                  </button>
                ))}
              </div>
            </section>
          ))}
          {!found.length && (
            <section>
              <h2 className="mb-3 text-sm text-dim">
                Not in the list. What is <b className="text-white">{text.trim()}</b> in your project?
              </h2>
              <div className="flex flex-wrap gap-2">
                {(Object.keys(KINDS) as Kind[]).map((kind) => (
                  <button key={kind} onClick={() => onAdd(kind, text.trim())} className="flex items-center gap-2 rounded-lg border border-line bg-bg px-3 py-2 text-sm hover:border-accent hover:text-white">
                    <Icon name={KIND_ICON[kind]} className={TONE[toneOf(kind)].split(" ")[1]} /> {KINDS[kind].label}
                  </button>
                ))}
              </div>
            </section>
          )}
        </div>
      </div>
    </div>
  );
}

function Brand({ name, kind }: { name: string; kind: Kind }) {
  const logo = brandOf(name);
  return logo ? <img src={iconImage(logo)} alt="" className={`size-4 object-contain ${onDark(logo)}`} /> : <Icon name={KIND_ICON[kind]} className="size-4 text-dim" />;
}
