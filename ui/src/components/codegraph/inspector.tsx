import { type ReactNode, useMemo, useState } from "react";
import { baseName, callsOf, type Edge, type Impact, type Index, nameIn, type Scope } from "@/lib/codegraph";
import { ROLE_COLOR } from "./drawing";
import type { Target } from "./side";

interface Props {
  index: Index;
  scope: Scope;
  file: number;
  impact?: Impact;
  /** Shows what a change reaches, instead of what the file has. */
  reach: boolean;
  onPick: (file: number) => void;
  onSource: (to: Target) => void;
  onAsk: () => void;
}
export function Inspector({ index, scope, file, impact, reach, onPick, onSource, onAsk }: Props) {
  const f = index.files[file]!;
  const most = (i: number) => scope.usedBy.get(i)?.length ?? 0;
  const usedBy = [...(scope.usedBy.get(file) ?? [])].sort((a, b) => most(b.from) - most(a.from));
  const uses = [...(scope.uses.get(file) ?? [])].sort((a, b) => a.line - b.line);
  const calls = useMemo(() => callsOf(index, file), [index, file]);
  const cycle = scope.cycles.find((c) => c.files.includes(file));
  const tests = impact?.reached.filter((r) => index.files[r.file]!.role === "test") ?? [];
  const relation = (e: Edge, other: number) => <Row key={other} index={index} scope={scope} file={other} note={`${e.type_only ? "type " : ""}:${e.line}`} onPick={() => onPick(other)} onNote={() => onSource({ file: e.from, line: e.line })} />;
  return (
    <aside aria-label="Details" className="w-[340px] shrink-0 overflow-y-auto border-l border-line bg-panel p-4 text-xs max-md:hidden">
      <p className="text-[11px]" style={{ color: ROLE_COLOR[f.role] }}>
        {f.role} · {f.problem ? <span className="text-yellow">partly read</span> : <span title="Every relation here is an import, a path or a call written in the code">verified</span>}
      </p>
      <h2 className="text-lg leading-7 font-bold break-words text-white">{baseName(f.path)}</h2>
      <p className="break-all text-dim">
        {f.path}:1:1 <span className="whitespace-nowrap">· {f.lines} lines</span>
      </p>
      {f.problem && <p className="mt-1 text-yellow">{f.problem}</p>}
      <div className="my-3 flex gap-2">
        <button onClick={() => onSource({ file })} className="rounded-lg bg-accent px-3 py-1.5 font-bold text-bg hover:brightness-110">
          Open source
        </button>
        <button onClick={onAsk} title="Leaves it written in the chat" className="rounded-lg border border-line px-3 py-1.5 hover:bg-selected">
          Ask about it
        </button>
      </div>
      <dl className="grid grid-cols-3 border-y border-line py-2 text-dim">
        {[["used by", usedBy.length, "text-accent"], ["uses", uses.length, "text-teal"], ["impact", impact?.reached.length ?? "…", "text-yellow"]].map(([name, count, color]) => (
          <div key={name} className="flex flex-col-reverse">
            <dt>{name}</dt>
            <dd className={`text-xl leading-7 font-bold ${color}`}>{count}</dd>
          </div>
        ))}
      </dl>
      {reach ? (
        <>
          <Title right="codegraph_impact">What the agent receives</Title>
          <pre className="max-h-96 overflow-auto rounded-md border border-line bg-bg p-2.5 text-[11px] leading-[1.55] break-words whitespace-pre-wrap">{impact ? JSON.stringify(impact.answer, null, 1) : "…"}</pre>
          <Title right={tests.length}>Tests that reach it</Title>
          {impact && !tests.length && <p className="text-dim">None: no test imports it, directly or through others.</p>}
          <Some all={tests} first={12}>{(r) => <Row key={r.file} index={index} scope={scope} file={r.file} onPick={() => onPick(r.file)} />}</Some>
        </>
      ) : (
        <>
          <Title right={usedBy.length}>Used by</Title>
          <Some key={`by${file}`} all={usedBy} first={7}>{(e) => relation(e, e.from)}</Some>
          <Title right={uses.length}>Uses</Title>
          <Some key={`uses${file}`} all={uses} first={6}>{(e) => relation(e, e.to)}</Some>
          {calls.by.length > 0 && (
            <>
              <Title right={calls.by.length}>Called by</Title>
              <Some key={`called${file}`} all={calls.by} first={6}>
                {(c) => <Called key={`${c.from}:${c.by}:${c.name}:${c.line}`} from={c.by || baseName(index.files[c.from]!.path)} to={c.name} title={index.files[c.from]!.path} line={c.line} onPick={() => onPick(c.from)} onNote={() => onSource({ file: c.from, line: c.line })} />}
              </Some>
            </>
          )}
          {calls.to.length > 0 && (
            <>
              <Title right={calls.to.length}>Calls</Title>
              <Some key={`calls${file}`} all={calls.to} first={6}>
                {(c) => <Called key={`${c.to}:${c.by}:${c.name}:${c.line}`} from={c.by || baseName(f.path)} to={c.name} title={index.files[c.to]!.path} line={c.line} onPick={() => onPick(c.to)} onNote={() => onSource({ file, line: c.line })} />}
              </Some>
            </>
          )}
          {calls.by.length + calls.to.length > 0 && <p className="mt-1 text-[11px] text-dim">Calls through a value, as in x.name(), need its type and are not here.</p>}
          <Title right={f.symbols.length}>Symbols</Title>
          <Some key={`has${file}`} all={f.symbols} first={6}>
            {(s) => (
              <button key={`${s.name}:${s.line}:${s.column}`} title={`${s.exported ? "exported " : ""}${s.kind}`} onClick={() => onSource({ file, line: s.line })} className="flex w-full py-0.5 text-left hover:text-white">
                <span aria-hidden className="w-6 shrink-0 text-yellow">{s.kind.slice(0, 2)}</span>
                <span className="truncate">{s.name}</span>
                <span className="ml-auto pl-2 text-dim">:{s.line}</span>
              </button>
            )}
          </Some>
          {cycle && (
            <p className="mt-3.5 text-red">
              ↻ In a cycle{cycle.runtime ? "" : " of types only"}: {[...cycle.path, cycle.path[0]!].map((i) => baseName(index.files[i]!.path)).join(" → ")}
            </p>
          )}
        </>
      )}
    </aside>
  );
}

const Title = ({ right, children }: { right: ReactNode; children: ReactNode }) => (
  <h3 className="mt-4 mb-1 flex justify-between font-semibold text-dim">
    {children}
    <span className="font-normal">{right}</span>
  </h3>
);

function Some<T>({ all, first, children }: { all: T[]; first: number; children: (one: T) => ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      {(open ? all : all.slice(0, first)).map(children)}
      {!open && all.length > first && (
        <button onClick={() => setOpen(true)} className="py-0.5 text-dim hover:text-white">
          {all.length - first} more…
        </button>
      )}
    </>
  );
}

/** One symbol calls another; a click goes to the other file. */
const Called = ({ from, to, title, line, onPick, onNote }: { from: string; to: string; title: string; line: number; onPick: () => void; onNote: () => void }) => (
  <div className="flex items-center py-0.5">
    <button onClick={onPick} title={title} className="truncate text-left hover:text-white">
      {from} <span className="text-dim">→</span> {to}
    </button>
    <button onClick={onNote} title="See the call" className="ml-auto pl-2 whitespace-nowrap text-dim hover:text-white">
      :{line}
    </button>
  </div>
);

function Row({ index, scope, file, note, onPick, onNote }: { index: Index; scope: Scope; file: number; note?: string; onPick: () => void; onNote?: () => void }) {
  const f = index.files[file]!;
  return (
    <div className="flex items-center py-0.5">
      <span className="mr-2.5 size-2 shrink-0 rounded-full" style={{ background: ROLE_COLOR[f.role] }} />
      <button onClick={onPick} title={f.path} className="truncate text-left hover:text-white">
        {nameIn(scope, f).replace(/^components\//, "…/")}
      </button>
      {note && (
        <button onClick={onNote} title="See where" className="ml-auto pl-2 whitespace-nowrap text-dim hover:text-white">
          {note}
        </button>
      )}
    </div>
  );
}
