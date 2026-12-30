import { type ReactNode, useMemo } from "react";
import type { Finding } from "@/lib/audit";
import { SEV_COLOR, SEV_LABEL } from "@/lib/audit";
import { bestCut, CARD, type Flaw, isOpen, layout, leads, REACH, type ReachId, reachKey, seenLive, telling, WHO, WHOS } from "@/lib/security-map";
import { PanZoom } from "./pan-zoom";

export const MAIN = "h-9 rounded-lg bg-accent px-4 text-[13px] font-bold whitespace-nowrap text-bg hover:brightness-110 disabled:opacity-40";
export const BTN = "h-9 rounded-lg border border-line px-3.5 text-[13px] whitespace-nowrap hover:bg-selected disabled:opacity-40";
const H = "mt-6 mb-2 text-[13px] font-semibold text-dim";
/** Room of the floating summary. */
const BELOW = 128;

interface MapProps {
  flaws: Flaw[];
  cuts: ReadonlySet<string>;
  picked?: string;
  /** Accounts were given, so what a logged-in customer can do was tested. */
  accounts: boolean;
  done: boolean;
  onPick: (id: string) => void;
}

const curve = (x1: number, y1: number, x2: number, y2: number) => `M${x1} ${y1}C${(x1 + x2) / 2} ${y1} ${(x1 + x2) / 2} ${y2} ${x2} ${y2}`;

/** Who gets in, through what, what that reaches, and what must be protected. */
export function SecurityMap({ flaws, cuts, picked, accounts, done, onPick }: MapProps) {
  const at = useMemo(() => layout(flaws), [flaws]);
  const mid = (y: number) => y + CARD.h / 2;
  const open = flaws.filter((f) => isOpen(f, cuts));
  const lit = (f: Flaw) => picked === f.id || (!!f.to && f.to !== "data" && picked === reachKey(f.to));

  /** Red goes to the data, yellow ends before it, gray and dotted was cut. */
  const line = (key: string, d: string, way: "open" | "ends" | "cut", strong: boolean) => (
    <path key={key} d={d} fill="none" strokeLinecap="round" stroke={way === "cut" ? "var(--color-dim)" : way === "ends" ? "var(--color-yellow)" : "var(--color-red)"} strokeWidth={strong ? 2.6 : 1.6} strokeOpacity={strong ? 1 : way === "cut" ? 0.45 : way === "ends" ? 0.65 : 0.4} strokeDasharray={way === "cut" ? "2 7" : strong ? "8 6" : undefined} />
  );
  const lines: ReactNode[] = at.ordered.flatMap((f) => {
    const y = mid(at.flawY.get(f.id)!);
    const way = !leads(f) ? "ends" : isOpen(f, cuts) ? "open" : "cut";
    const from = line(`w${f.id}`, curve(CARD.who.x + CARD.who.w, mid(at.who.get(f.who)!), CARD.flaw.x, y), cuts.has(f.id) ? "cut" : way, lit(f));
    if (!f.to) return [from];
    const [x, to] = f.to === "data" ? [CARD.data.x, at.data] : [CARD.reach.x, at.reach.get(f.to)!];
    return [from, line(`f${f.id}`, curve(CARD.flaw.x + CARD.flaw.w, y, x, mid(to)), cuts.has(f.id) ? "cut" : way, lit(f))];
  });
  for (const [id, y] of at.reach) {
    if (!REACH[id].data) continue;
    const through = at.ordered.filter((f) => f.to === id);
    lines.push(line(`r${id}`, curve(CARD.reach.x + CARD.reach.w, mid(y), CARD.data.x, mid(at.data)), through.some((f) => isOpen(f, cuts)) ? "open" : "cut", through.some(lit)));
  }

  return (
    <PanZoom width={at.width} height={at.height} bottom={BELOW} label="Paths to the customer data">
      {([["Who", CARD.who.x], ["Gets in through", CARD.flaw.x], ["Reaches", CARD.reach.x], ["Protect", CARD.data.x]] as const).map(([title, x]) => (
        <span key={title} className="absolute top-0 text-sm whitespace-nowrap text-dim" style={{ left: x }}>
          {title}
        </span>
      ))}
      <svg className="pointer-events-none absolute inset-0 overflow-visible" width={at.width} height={at.height} aria-hidden>
        {lines}
      </svg>
      {WHOS.map((w) => {
        const off = w === "customer" && !accounts;
        return (
          <Card key={w} box={CARD.who} y={at.who.get(w)!} title={WHO[w].title} on={picked === `who:${w}`} onClick={off || w === "customer" ? () => onPick(`who:${w}`) : undefined} look={off ? "border-dashed border-line bg-bg" : "border-line bg-bg"}>
            {off ? <span className="text-accent">+ add test accounts</span> : WHO[w].sub}
          </Card>
        );
      })}
      {at.ordered.map((f) => (
        <Card key={f.id} box={CARD.flaw} y={at.flawY.get(f.id)!} title={f.title} cut={cuts.has(f.id)} on={picked === f.id} onClick={() => onPick(f.id)}>
          <b className={SEV_COLOR[f.severity]}>{SEV_LABEL[f.severity]}</b> {f.where}
        </Card>
      ))}
      {[...at.reach].map(([id, y]) => (
        <Card key={id} box={CARD.reach} y={y} title={REACH[id].title} cut={cuts.has(reachKey(id))} on={picked === reachKey(id)} onClick={() => onPick(reachKey(id))}>
          {REACH[id].sub}
        </Card>
      ))}
      <Card box={CARD.data} y={at.data} title="Customer data" look={open.length ? "border-red bg-[color-mix(in_srgb,var(--color-red)_14%,var(--color-bg))]" : done && flaws.some(leads) ? "border-green bg-[color-mix(in_srgb,var(--color-green)_14%,var(--color-bg))]" : "border-line bg-bg"}>
        what must not leak
      </Card>
    </PanZoom>
  );
}

function Card({ box, y, title, cut, on, look, onClick, children }: { box: { x: number; w: number }; y: number; title: string; cut?: boolean; on?: boolean; look?: string; onClick?: () => void; children: ReactNode }) {
  const Tag = onClick ? "button" : "div";
  return (
    <Tag
      onClick={onClick}
      aria-pressed={onClick ? !!on : undefined}
      title={title}
      className={`absolute flex flex-col justify-center rounded-lg border px-3.5 text-left ${on ? "border-accent bg-selected" : cut ? "border-dashed border-line bg-panel" : (look ?? "border-line bg-raised")} ${onClick ? "cursor-pointer hover:border-accent" : ""}`}
      style={{ left: box.x, top: y, width: box.w, height: CARD.h }}
    >
      <span className={`block w-full truncate text-[13px] font-bold ${cut ? "text-dim line-through" : "text-white"}`}>{title}</span>
      <span className={`block w-full truncate text-xs text-dim ${cut ? "opacity-60" : ""}`}>{children}</span>
    </Tag>
  );
}

const nameOf = (id: string, flaws: Flaw[]) => (id.startsWith("reach:") ? REACH[id.slice(6) as ReachId].title : (flaws.find((f) => f.id === id)?.title ?? id));
const some = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** What floats over the map: how many paths are open, and the next thing to do about it. */
export function Exposure({ flaws, cuts, running, onCut, onTickets }: { flaws: Flaw[]; cuts: ReadonlySet<string>; running: boolean; onCut: (id: string) => void; onTickets: () => void }) {
  const all = flaws.filter(leads);
  const open = all.filter((f) => isOpen(f, cuts));
  const next = bestCut(flaws, cuts);
  const closed = all.length - open.length;
  const proven = open.filter(seenLive).length;
  const behind = flaws.filter((f) => leads(f) && !cuts.has(f.id) && !isOpen(f, cuts)).length;
  return (
    <section aria-label="Exposure" className="absolute right-5 bottom-5 left-5 flex items-center gap-6 rounded-2xl border border-line bg-panel px-6 py-4 shadow-2xl shadow-black/50">
      <span className={`text-5xl font-bold tabular-nums ${open.length ? "text-red" : closed ? "text-green" : "text-dim"}`}>{open.length}</span>
      <div className="min-w-0 flex-1 text-sm">
        <p className="font-bold text-white">{open.length ? `of ${some(all.length, "path")} still ${open.length === 1 ? "reaches" : "reach"} the customer data` : "No known path reaches the customer data"}</p>
        {open.length && next ? (
          <p className="text-dim">
            Best next cut: <b className="font-semibold text-accent">{nameOf(next.id, flaws)}</b>, closes {some(next.closes, "path")}. {[proven && `${proven} proven on the running copy`, open.length - proven && `${open.length - proven} seen only in the code`].filter(Boolean).join(", ")}.
          </p>
        ) : (
          <p className="text-dim">
            {closed > 0 && `${some(cuts.size, "change")} would close ${some(closed, "path")}. `}
            {behind > 0 && `${some(behind, "flaw")} behind a cut still need${behind === 1 ? "s" : ""} a fix, without the rush. `}
            {running ? "Still testing." : "What was not tested stays unknown."}
          </p>
        )}
      </div>
      {open.length && next ? (
        <button onClick={() => onCut(next.id)} className={MAIN}>
          ✂ Cut there
        </button>
      ) : (
        closed > 0 && (
          <button onClick={onTickets} title="Writes the request in the chat; nothing is created until you send it" className={MAIN}>
            Open {some(cuts.size, "ticket")}
          </button>
        )
      )}
    </section>
  );
}

const PANEL = "text-[13px] leading-relaxed";

function Code({ from, lines, hot }: { from: number; lines: string[]; hot?: number }) {
  return (
    <pre className="overflow-x-auto rounded-lg bg-bg py-2 text-xs leading-5">
      <code className="block w-max min-w-full">
        {lines.map((text, i) => (
          <span key={i} className={`flex ${from + i === hot ? "bg-red/20 text-white" : "text-dim"}`}>
            <span className="w-11 shrink-0 pr-3 text-right opacity-60 select-none">{from + i}</span>
            <span className="pr-3 whitespace-pre">{text || " "}</span>
          </span>
        ))}
      </code>
    </pre>
  );
}

function Spot({ found }: { found: Finding }) {
  return (
    <div className="mb-3">
      <p className="mb-1.5 font-mono text-xs break-all text-text">{found.where}</p>
      {found.context ? <Code from={found.context.from} lines={found.context.lines} hot={found.line} /> : found.evidence && <pre className="overflow-x-auto rounded-lg bg-bg px-3 py-2 text-xs text-text">{found.evidence}</pre>}
    </div>
  );
}

interface FlawProps {
  flaw: Flaw;
  cut: boolean;
  onCut: () => void;
  onRepeat?: () => void;
  onFix: () => void;
}
/** One flaw: how bad, the exact place in the code, what the running copy answered, and what to do. */
export function FlawPanel({ flaw: f, cut, onCut, onRepeat, onFix }: FlawProps) {
  const live = seenLive(f);
  const [first, ...rest] = f.code;
  const as = f.proof && Object.values(f.proof.reqHeaders).map((v) => /\{\{(.+)\}\}/.exec(v)?.[1]).find(Boolean);
  return (
    <div className={PANEL}>
      <h2 className="text-lg font-bold text-white">{f.title}</h2>
      <p className="break-all text-dim">
        <span className={SEV_COLOR[f.severity]}>{SEV_LABEL[f.severity]}</span>
        {f.cwe && ` · ${f.cwe}`} · {f.where}
      </p>
      <p className="mt-3">{f.what}</p>
      <p className="mt-3">
        <span className={live ? "text-red" : "text-yellow"}>● {live && first ? "Seen twice:" : "Seen once:"}</span> {live && first ? "in the code and on the running copy" : live ? "on the running copy" : "in the code. Confirm it before fixing: a scanner can be wrong"}
      </p>
      {!leads(f) && <p className="mt-2 text-dim">{f.to ? "It does not reach the customer data by itself." : "phx knows no way from it to the customer data."}</p>}

      {first ? (
        <>
          <h3 className={H}>Where to fix</h3>
          <Spot found={first} />
          {rest.length > 0 && (
            <details>
              <summary className="cursor-pointer text-accent">{some(rest.length, "more place")}</summary>
              <div className="mt-3">
                {rest.map((r) => (
                  <Spot key={r.key} found={r} />
                ))}
              </div>
            </details>
          )}
        </>
      ) : f.place ? (
        <>
          <h3 className={H}>Where the route is declared</h3>
          <p className="mb-1.5 font-mono text-xs break-all text-text">
            {f.place.file}:{f.place.line}
          </p>
          <Code from={f.place.context.from} lines={f.place.context.lines} hot={f.place.line} />
        </>
      ) : (
        live && <p className="mt-4 text-dim">phx did not find in the code the line that declares this route.</p>
      )}

      {f.proof && (
        <>
          <h3 className={H}>What the target answered</h3>
          <div className="overflow-hidden rounded-lg bg-bg py-2 font-mono text-xs">
            <p className="px-3 break-all text-dim">
              {f.proof.method} {f.proof.path} {as && `as ${as}`}
            </p>
            <p className="mt-1 bg-red/20 px-3 py-0.5 break-all text-white">
              {f.proof.status} {telling(f.proof)}
            </p>
          </div>
          {f.reading && <p className="mt-2 text-dim">{f.reading}</p>}
        </>
      )}

      <h3 className={H}>What to do</h3>
      <p className="text-white">{f.todo}</p>
      <div className="mt-4 flex flex-wrap gap-2">
        {leads(f) && (
          <button onClick={onCut} className={cut ? BTN : MAIN}>
            {cut ? "Undo this cut" : "✂ Try this cut"}
          </button>
        )}
        {onRepeat && (
          <button onClick={onRepeat} className={BTN}>
            Repeat by hand
          </button>
        )}
        <button onClick={onFix} className={BTN}>
          Fix it in the chat
        </button>
      </div>
    </div>
  );
}

/** What several flaws lead to: closing it closes all of them at once, when one change can do that. */
export function ReachPanel({ id, flaws, cut, onCut, onPick }: { id: ReachId; flaws: Flaw[]; cut: boolean; onCut: () => void; onPick: (id: string) => void }) {
  const reach = REACH[id];
  const through = flaws.filter((f) => f.to === id);
  return (
    <div className={PANEL}>
      <h2 className="text-lg font-bold text-white">{reach.title}</h2>
      <p className="text-dim">{reach.sub}</p>
      <p className="mt-3">This is what these flaws usually give to an attacker. phx did not go further than the flaw itself.</p>
      <h3 className={H}>{some(through.length, "flaw")} lead here</h3>
      <ul className="space-y-1">
        {through.map((f) => (
          <li key={f.id}>
            <button onClick={() => onPick(f.id)} className="text-left hover:text-white hover:underline">
              <span className={SEV_COLOR[f.severity]}>{SEV_LABEL[f.severity]}</span> {f.title} <span className="text-dim">{f.where}</span>
            </button>
          </li>
        ))}
      </ul>
      <h3 className={H}>What to do</h3>
      <p className="text-white">{reach.todo ?? "No single change closes this: fix each flaw above."}</p>
      {reach.todo && reach.data && (
        <button onClick={onCut} className={`mt-4 ${cut ? BTN : MAIN}`}>
          {cut ? "Undo this cut" : "✂ Try this cut"}
        </button>
      )}
    </div>
  );
}

/** The plan as a request for the chat, with the place and the proof of each change. */
export function ticketsFor(flaws: Flaw[], cuts: ReadonlySet<string>): string {
  const placeOf = (f: Flaw) => f.code[0]?.where ?? (f.place ? `${f.place.file}:${f.place.line}` : f.where);
  const lines = [...cuts].map((id, i) => {
    const flaw = flaws.find((f) => f.id === id);
    if (flaw) return `${i + 1}. ${flaw.title} (${SEV_LABEL[flaw.severity]}${flaw.cwe ? `, ${flaw.cwe}` : ""}) at ${placeOf(flaw)}\n   Change: ${flaw.todo}\n   Done when: ${seenLive(flaw) ? `the same request (${flaw.where}) no longer gets through` : "the audit no longer reports it"}.`;
    const reach = id.slice(6) as ReachId;
    const through = flaws.filter((f) => f.to === reach);
    return `${i + 1}. ${REACH[reach].title}: closes ${through.map((f) => `${f.title} (${placeOf(f)})`).join(", ")}\n   Change: ${REACH[reach].todo}\n   Done when: the change is in place. The flaws behind it still need their own fix.`;
  });
  return `Open one ticket for each change of this security plan. Do not change any code yet.\n\n${lines.join("\n")}`;
}

