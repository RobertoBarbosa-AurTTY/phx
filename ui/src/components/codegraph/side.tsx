import { type ReactNode, useMemo, useState } from "react";
import { baseName, type Branch, type Edge, type Index, inPackage, type Kind, KINDS, type Role, type Scope, nameIn, treeOf } from "@/lib/codegraph";
import { ROLE_COLOR } from "./drawing";

export type Relation = "code" | "types";
export interface Filters {
  roles: ReadonlySet<Role>;
  relations: ReadonlySet<Relation>;
  /** Only the files in a cycle. */
  cycles: boolean;
}
export const ALL: Filters = { roles: new Set(["module", "component", "test"]), relations: new Set(["code", "types"]), cycles: false };
const flip = <T,>(set: ReadonlySet<T>, one: T) => {
  const next = new Set(set);
  if (!next.delete(one)) next.add(one);
  return next;
};

/** Of each folder; the rest shows when asked for. */
const FIRST = 9;
const FOUND = 30;
const ROW = "flex w-full items-center rounded px-2 py-0.5 text-left hover:bg-selected";

export interface Target {
  file: number;
  line?: number;
}
interface Props {
  index: Index;
  scope: Scope;
  picked?: number;
  query: string;
  onQuery: (text: string) => void;
  onPick: (to: Target) => void;
  filters: Filters;
  onFilters: (filters: Filters) => void;
  onKind: (kind: Kind) => void;
}
export function Side({ index, scope, picked, query, onQuery, onPick, filters, onFilters, onKind }: Props) {
  const tree = useMemo(() => treeOf(index, scope.files, scope.whole), [index, scope]);
  const counts = useMemo(() => {
    const kinds = new Map<Kind, number>();
    const roles = new Map<Role, number>();
    for (const i of scope.files) {
      const f = index.files[i]!;
      roles.set(f.role, (roles.get(f.role) ?? 0) + 1);
      for (const s of f.symbols) kinds.set(s.kind, (kinds.get(s.kind) ?? 0) + 1);
    }
    return { roles, kinds: KINDS.flatMap((k) => (kinds.has(k) ? [[k, kinds.get(k)!] as const] : [])).sort((a, b) => b[1] - a[1]) };
  }, [index, scope]);
  const types = scope.edges.filter((e: Edge) => e.type_only).length;
  return (
    <aside aria-label="Files and filters" className="w-[262px] shrink-0 overflow-y-auto border-r border-line p-3.5 text-xs max-lg:hidden">
      <input type="search" value={query} onChange={(e) => onQuery(e.target.value)} aria-label="Search file or symbol" placeholder="Search file or symbol…" className="mb-3 w-full rounded-md border border-line bg-panel px-2.5 py-1.5 outline-none placeholder:text-dim focus:border-accent" />
      {query.trim() ? <Found index={index} scope={scope} query={query.trim().toLowerCase()} onPick={onPick} /> : <Folder key={scope.whole ? "*" : index.files[scope.files[0] ?? 0]?.package} branch={tree} index={index} whole={scope.whole} depth={0} picked={picked} onPick={(file) => onPick({ file })} />}

      <Title>Nodes</Title>
      {(["module", "component", "test"] as const).map((role) => (
        <Toggle key={role} color={ROLE_COLOR[role]} name={`${role}s`} count={counts.roles.get(role) ?? 0} on={filters.roles.has(role)} onFlip={() => onFilters({ ...filters, roles: flip(filters.roles, role) })} />
      ))}
      <Title>Symbols inside</Title>
      {counts.kinds.map(([kind, count]) => (
        <button key={kind} onClick={() => onKind(kind)} title={`List each ${kind}`} className={`${ROW} opacity-45 hover:opacity-100`}>
          <Dot color="var(--color-line)" />
          {kind}
          <Count>{count}</Count>
        </button>
      ))}
      <Title>Relations</Title>
      <Toggle color="var(--color-accent)" name="imports" count={scope.edges.length - types} on={filters.relations.has("code")} onFlip={() => onFilters({ ...filters, relations: flip(filters.relations, "code") })} />
      <Toggle color="var(--color-teal)" name="type only" count={types} on={filters.relations.has("types")} onFlip={() => onFilters({ ...filters, relations: flip(filters.relations, "types") })} />
      <button aria-pressed={filters.cycles} title="Show only the files in a cycle" onClick={() => onFilters({ ...filters, cycles: !filters.cycles })} className={`${ROW} aria-pressed:bg-selected aria-pressed:text-white`}>
        <Dot color="var(--color-red)" />
        in a cycle
        <Count>{scope.inCycle.size}</Count>
      </button>
    </aside>
  );
}

const Title = ({ children }: { children: ReactNode }) => <h2 className="mt-4 mb-1 font-semibold text-dim">{children}</h2>;
const Dot = ({ color }: { color: string }) => <span className="mr-2.5 size-2 shrink-0 rounded-full" style={{ background: color }} />;
const Count = ({ children }: { children: ReactNode }) => <span className="ml-auto pl-2 text-dim">{children}</span>;
const Toggle = ({ color, name, count, on, onFlip }: { color: string; name: string; count: number; on: boolean; onFlip: () => void }) => (
  <button aria-pressed={on} onClick={onFlip} title={on ? "Hide" : "Show"} className={`${ROW} ${on ? "" : "line-through opacity-40"}`}>
    <Dot color={color} />
    {name}
    <Count>{count}</Count>
  </button>
);

function Folder({ branch, index, whole, depth, picked, onPick }: { branch: Branch; index: Index; whole: boolean; depth: number; picked?: number; onPick: (file: number) => void }) {
  const here = picked !== undefined && index.files[picked] ? (whole ? index.files[picked].path : inPackage(index.files[picked])) : "";
  const [flipped, setFlipped] = useState<ReadonlyMap<string, boolean>>(new Map());
  const [all, setAll] = useState(false);
  const files = [...branch.files].sort((a, b) => (index.files[a]!.path < index.files[b]!.path ? -1 : 1));
  const shown = all ? files : files.filter((f, i) => i < FIRST || f === picked);
  const pad = { paddingLeft: 8 + depth * 18 };
  return (
    <>
      {[...branch.branches].sort((a, b) => (a.name < b.name ? -1 : 1)).map((b) => {
        const open = flipped.get(b.path) ?? (b.path === "src" || here.startsWith(`${b.path}/`));
        return (
          <div key={b.path}>
            <button aria-expanded={open} onClick={() => setFlipped(new Map(flipped).set(b.path, !open))} className={ROW} style={pad}>
              <span aria-hidden className="mr-2 text-[10px]">{open ? "▾" : "▸"}</span>
              <span className="truncate">{b.name}</span>
              <Count>{b.path === "src" ? "" : b.count}</Count>
            </button>
            {open && <Folder branch={b} index={index} whole={whole} depth={depth + 1} picked={picked} onPick={onPick} />}
          </div>
        );
      })}
      {shown.map((f) => (
        <button key={f} onClick={() => onPick(f)} aria-current={f === picked || undefined} title={index.files[f]!.path} className={`${ROW} aria-[current]:bg-selected aria-[current]:font-bold aria-[current]:text-white`} style={pad}>
          <span className="truncate">{baseName(index.files[f]!.path)}</span>
        </button>
      ))}
      {files.length > shown.length && (
        <button onClick={() => setAll(true)} className={`${ROW} text-dim`} style={pad}>
          {files.length - shown.length} more…
        </button>
      )}
    </>
  );
}

function Found({ index, scope, query, onPick }: { index: Index; scope: Scope; query: string; onPick: (to: Target) => void }) {
  const found = useMemo(() => {
    const files = scope.files.filter((i) => index.files[i]!.path.toLowerCase().includes(query)).map((file) => ({ file, name: baseName(index.files[file]!.path), line: undefined as number | undefined, where: nameIn(scope, index.files[file]!) }));
    const symbols = scope.files.flatMap((file) => index.files[file]!.symbols.filter((s) => s.name.toLowerCase().includes(query)).map((s) => ({ file, name: s.name, line: s.line as number | undefined, where: `${nameIn(scope, index.files[file]!)}:${s.line}` })));
    const exact = (name: string) => (name.toLowerCase() === query ? 0 : name.toLowerCase().startsWith(query) ? 1 : 2);
    return [...files, ...symbols].sort((a, b) => exact(a.name) - exact(b.name));
  }, [index, scope, query]);
  if (!found.length) return <p className="px-2 text-dim">Nothing with this name.</p>;
  return (
    <>
      {found.slice(0, FOUND).map((f) => (
        <button key={`${f.where} ${f.name}`} onClick={() => onPick(f)} className="block w-full rounded px-2 py-1 text-left hover:bg-selected">
          <span className="block truncate text-white">{f.name}</span>
          <span className="block truncate text-[11px] text-dim">{f.where}</span>
        </button>
      ))}
      {found.length > FOUND && <p className="px-2 py-1 text-dim">{found.length - FOUND} more: write more of the name.</p>}
    </>
  );
}
