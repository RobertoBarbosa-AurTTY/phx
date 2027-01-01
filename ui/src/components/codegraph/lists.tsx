import { type ReactNode, useMemo } from "react";
import { baseName, callCounts, folderOf, type Index, type Kind, KINDS, nameIn, type Scope, symbolKey, symbolUse } from "@/lib/codegraph";
import type { Target } from "./side";

const PAGE = "min-h-0 flex-1 overflow-y-auto p-6 text-[13px]";
const CARD = "rounded-lg border border-line bg-panel p-4";
const MOST = 300;
interface Props {
  index: Index;
  scope: Scope;
  onPick: (file: number) => void;
}

/** Every symbol of the scope, by kind and by the text of the search. */
export function Symbols({ index, scope, query, kind, onKind, onSource }: Props & { query: string; kind?: Kind; onKind: (kind: Kind | undefined) => void; onSource: (to: Target) => void }) {
  const text = query.trim().toLowerCase();
  const called = useMemo(() => callCounts(index), [index]);
  const all = useMemo(() => {
    const found = scope.files.flatMap((file) => index.files[file]!.symbols.filter((s) => (!kind || s.kind === kind) && (!text || s.name.toLowerCase().includes(text))).map((s) => ({ ...s, file, use: symbolUse(scope, file, s.name) })));
    return found.sort((a, b) => b.use.named - a.use.named || (a.name < b.name ? -1 : 1));
  }, [index, scope, kind, text]);
  return (
    <div className={PAGE}>
      <div role="group" aria-label="Kind" className="mb-4 flex flex-wrap gap-2">
        {[undefined, ...KINDS].map((k) => (
          <button key={k ?? "all"} aria-pressed={k === kind} onClick={() => onKind(k)} className="rounded-lg border border-line px-3 py-1 text-dim hover:bg-selected aria-pressed:border-accent aria-pressed:text-white">
            {k ?? "all"}
          </button>
        ))}
      </div>
      <table className="w-full table-fixed text-left">
        <thead className="text-dim">
          <tr className="border-b border-line [&>th]:pb-2 [&>th]:font-semibold">
            <th className="w-28">Kind</th>
            <th>Name</th>
            <th>Where</th>
            <th className="w-24">Exported</th>
            <th className="w-32" title="Files that import it by its name. The ones that import the whole file (*) may use it too: that is not checked.">
              Imported by
            </th>
            <th className="w-16" title="Calls by its name, in this file too. One through a value, as in x.name(), needs its type and is not counted.">
              Calls
            </th>
          </tr>
        </thead>
        <tbody>
          {all.slice(0, MOST).map((s) => (
            <tr key={`${s.file}:${s.line}:${s.column}`} className="border-b border-line/50 hover:bg-panel [&>td]:truncate [&>td]:py-1">
              <td className="text-yellow">{s.kind}</td>
              <td>
                <button onClick={() => onSource({ file: s.file, line: s.line })} className="text-white hover:text-accent">
                  {s.name}
                </button>
              </td>
              <td className="text-dim" title={index.files[s.file]!.path}>
                {nameIn(scope, index.files[s.file]!)}:{s.line}
              </td>
              <td className="text-dim">{s.exported ? "yes" : ""}</td>
              <td>
                {s.exported && s.use.named} {s.exported && s.use.whole > 0 && <span className="text-dim">+ {s.use.whole} maybe</span>}
              </td>
              <td>{called.get(symbolKey(s.file, s.name)) ?? ""}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {!all.length && <p className="mt-6 text-dim">No symbol matches.</p>}
      {all.length > MOST && <p className="mt-4 text-dim">The first {MOST} of {all.length}. Search on the left to find the others.</p>}
    </div>
  );
}

export function Cycles({ index, scope, onPick }: Props) {
  if (!scope.cycles.length) return <p className="grid flex-1 place-items-center text-dim">No file here imports itself through others.</p>;
  return (
    <div className={`${PAGE} flex flex-col gap-3`}>
      {scope.cycles.map((c) => (
        <section key={c.path.join()} className={CARD}>
          <h2 className="mb-3 flex items-baseline gap-3">
            <b className={c.runtime ? "text-red" : "text-yellow"}>↻ {c.runtime ? "At run time" : "Types only"}</b>
            <span className="text-dim">{c.runtime ? "Depending on which file loads first, one may see the other still empty." : "Gone once compiled: it does not affect the running program."}</span>
          </h2>
          <p className="flex flex-wrap items-center gap-2">
            {[...c.path, c.path[0]!].map((i, n) => (
              <span key={n} className="flex items-center gap-2">
                {n > 0 && <span className="text-dim">→</span>}
                <button onClick={() => onPick(i)} title={index.files[i]!.path} className="rounded border border-line bg-raised px-2 py-0.5 hover:border-accent hover:text-white">
                  {nameIn(scope, index.files[i]!)}
                </button>
              </span>
            ))}
          </p>
          {c.files.length > c.path.length && <p className="mt-3 text-dim">{c.files.length} files reach each other here; this is one way around.</p>}
        </section>
      ))}
    </div>
  );
}

export function Overview({ index, scope, onPick, onSource }: Props & { onSource: (to: Target) => void }) {
  const files = scope.files.map((i) => ({ i, ...index.files[i]! }));
  const used = (i: number) => scope.usedBy.get(i)?.length ?? 0;
  const folders = useMemo(() => {
    const all = new Map<string, { files: number; lines: number }>();
    for (const i of scope.files) {
      const f = index.files[i]!;
      const one = all.get(folderOf(f.path)) ?? { files: 0, lines: 0 };
      all.set(folderOf(f.path), { files: one.files + 1, lines: one.lines + f.lines });
    }
    return [...all].sort((a, b) => b[1].lines - a[1].lines);
  }, [index, scope]);
  const top = (by: (f: (typeof files)[number]) => number) => [...files].sort((a, b) => by(b) - by(a)).slice(0, 10).filter((f) => by(f) > 0);
  const most = Math.max(1, ...folders.map(([, f]) => f.lines));
  const inside = new Set(scope.files);
  const lost = index.unresolved.filter((u) => inside.has(u.file));
  const broken = files.filter((f) => f.problem);
  const alone = files.filter((f) => f.role !== "test" && !used(f.i) && !scope.uses.has(f.i));
  const link = (i: number, text = nameIn(scope, index.files[i]!)) => (
    <button onClick={() => onPick(i)} title={index.files[i]!.path} className="truncate text-left hover:text-accent">
      {text}
    </button>
  );
  const numbers: [string, ReactNode][] = [
    ["files", files.length],
    ["lines", files.reduce((sum, f) => sum + f.lines, 0).toLocaleString("en")],
    ["symbols", files.reduce((sum, f) => sum + f.symbols.length, 0)],
    ["relations", scope.edges.length],
    ["calls", index.calls.filter((c) => inside.has(c.from) && inside.has(c.to)).length],
    ["runtime cycles", scope.cycles.filter((c) => c.runtime).length],
    ["imports not found", lost.length],
  ];
  return (
    <div className={`${PAGE} flex flex-col gap-4`}>
      <dl className={`${CARD} grid grid-cols-4 gap-4 xl:grid-cols-7`}>
        {numbers.map(([name, value]) => (
          <div key={name} className="flex flex-col-reverse justify-end">
            <dt className="text-xs text-dim">{name}</dt>
            <dd className="text-2xl font-bold text-white">{value}</dd>
          </div>
        ))}
      </dl>
      <section className={CARD}>
        <h2 className="mb-3 font-bold text-white">Folders, by lines</h2>
        {folders.map(([name, f]) => (
          <div key={name} className="grid grid-cols-[minmax(0,18rem)_1fr_10rem] items-center gap-4 py-0.5">
            <span className="truncate" title={name}>{name || "."}</span>
            <span className="h-2 rounded-full bg-raised">
              <span className="block h-full rounded-full bg-blue" style={{ width: `${(f.lines / most) * 100}%` }} />
            </span>
            <span className="text-right text-dim">{f.lines.toLocaleString("en")} · {f.files} files</span>
          </div>
        ))}
      </section>
      <div className="grid gap-4 xl:grid-cols-2">
        <Ranking title="Most used" rows={top((f) => used(f.i)).map((f) => [f.i, link(f.i), `${used(f.i)} files`])} />
        <Ranking title="Longest" rows={top((f) => f.lines).map((f) => [f.i, link(f.i), `${f.lines} lines`])} />
        {lost.length > 0 && <Ranking title="Imports that lead nowhere" rows={lost.slice(0, 50).map((u, n) => [n, <button key="see" onClick={() => onSource({ file: u.file, line: u.line })} className="truncate text-left hover:text-accent">{nameIn(scope, index.files[u.file]!)}:{u.line}</button>, u.import])} />}
        {broken.length > 0 && <Ranking title="Not read to the end" rows={broken.slice(0, 50).map((f) => [f.i, link(f.i), f.problem])} />}
        {alone.length > 0 && <Ranking title="No import in or out" rows={alone.slice(0, 50).map((f) => [f.i, link(f.i), baseName(folderOf(f.path)) || "."])} />}
      </div>
    </div>
  );
}

const Ranking = ({ title, rows }: { title: string; rows: [number, ReactNode, ReactNode][] }) => (
  <section className={`${CARD} min-w-0`}>
    <h2 className="mb-3 font-bold text-white">{title}</h2>
    {rows.map(([key, what, value]) => (
      <p key={key} className="flex justify-between gap-4 py-0.5">
        {what}
        <span className="shrink-0 truncate text-dim">{value}</span>
      </p>
    ))}
  </section>
);
