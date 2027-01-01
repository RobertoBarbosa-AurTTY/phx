import { type ReactNode, useEffect, useMemo, useState } from "react";
import { codeImpact, messageOf } from "@/lib/api";
import { type Impact, type Index, type Kind, latestPackage, mostUsed, packagesOf, scopeOf } from "@/lib/codegraph";
import { DRAFT } from "@/lib/draft";
import { push } from "@/lib/router";
import { PageFrame } from "../page-frame";
import { useEngine } from "../use-engine";
import { GraphDrawing, ImpactDrawing } from "./drawing";
import { Inspector } from "./inspector";
import { Cycles, Overview, Symbols } from "./lists";
import { ALL, Side, type Target } from "./side";
import { Source } from "./source";
import { useGraph } from "./use-graph";

const VIEWS = ["graph", "symbols", "impact", "cycles", "overview"] as const;
type View = (typeof VIEWS)[number];
/** With more files than this, the graph draws only the picked one and what it touches. */
const DRAWN = 400;
const WHOLE = "*";
const Middle = ({ children }: { children: ReactNode }) => <p role="status" className="grid min-w-0 flex-1 place-items-center p-6 text-center text-dim">{children}</p>;

/** The package last looked at in each project. */
const kept = {
  read: (cwd: string) => {
    try {
      return localStorage.getItem(`phx.codegraph:${cwd}`) ?? undefined;
    } catch {
      return undefined;
    }
  },
  write: (cwd: string, name: string) => {
    try {
      localStorage.setItem(`phx.codegraph:${cwd}`, name);
    } catch {
      /* it is only not remembered */
    }
  },
  forget: (cwd: string) => {
    try {
      localStorage.removeItem(`phx.codegraph:${cwd}`);
    } catch {
      /* there was nothing to forget */
    }
  },
};

/** What the code of the tab's folder is made of, and what a change in it reaches. */
export function CodeGraphPage() {
  const { state, down } = useEngine();
  const tab = state?.tab;
  return <PageFrame current="/codegraph">{tab?.cwd ? <Project key={tab.cwd} cwd={tab.cwd} busy={tab.busy} /> : <Middle>{down ?? (state ? "Open a project in the chat first." : "")}</Middle>}</PageFrame>;
}

function Project({ cwd, busy }: { cwd: string; busy: boolean }) {
  const { index, error, busy: reading, load } = useGraph(cwd, busy);
  /** Another number makes the workspace anew, as when it was first opened. */
  const [visit, setVisit] = useState(0);
  if (!index) return <Middle>{error || "Reading the code…"}</Middle>;
  if (!index.files.length) return <Middle>There is no TypeScript, JavaScript, Python, Rust or Go in this folder. The graph does not read other languages.</Middle>;
  return <Workspace key={visit} cwd={cwd} index={index} error={error} reading={reading} onRead={() => void load()} onReset={() => (kept.forget(cwd), setVisit(visit + 1))} />;
}

function Workspace({ cwd, index, error, reading, onRead, onReset }: { cwd: string; index: Index; error: string; reading: boolean; onRead: () => void; onReset: () => void }) {
  const packages = useMemo(() => packagesOf(index), [index]);
  const [chosen, setChosen] = useState(() => kept.read(cwd) ?? latestPackage(index));
  const pack = chosen === WHOLE ? undefined : packages.includes(chosen ?? "") ? chosen : packages[0];
  const scope = useMemo(() => scopeOf(index, pack), [index, pack]);
  const [view, setView] = useState<View>("graph");
  /** By its path: the places change when files come and go. */
  const [path, setPath] = useState<string>();
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<Kind>();
  const [filters, setFilters] = useState(ALL);
  const [source, setSource] = useState<{ path: string; line?: number }>();

  const picked = useMemo(() => {
    const at = path === undefined ? -1 : index.files.findIndex((f) => f.path === path);
    return at < 0 ? mostUsed(index, scope) : at;
  }, [index, scope, path]);
  const pick = (file: number) => {
    const to = index.files[file]!;
    setPath(to.path);
    if (pack !== undefined && to.package !== pack) choose(to.package);
  };
  const choose = (name: string) => {
    setChosen(name);
    kept.write(cwd, name);
  };
  const open = ({ file, line }: Target) => setSource({ path: index.files[file]!.path, line });

  const file = picked === undefined ? undefined : index.files[picked]!.path;
  const [impact, setImpact] = useState<{ file: string; index: Index; got?: Impact; error?: string }>();
  useEffect(() => {
    if (!file) return;
    let gone = false;
    codeImpact(cwd, file).then(
      (got) => gone || setImpact({ file, index, got }),
      (e) => gone || setImpact({ file, index, error: messageOf(e) }),
    );
    return () => {
      gone = true;
    };
  }, [cwd, file, index]);
  // Of this file and of this reading: the places in it are those of `index`.
  const reach = impact?.file === file && impact?.index === index ? impact : undefined;

  const drawn = useMemo(() => {
    const edges = scope.edges.filter((e) => filters.relations.has(e.type_only ? "types" : "code"));
    let files = scope.files.filter((i) => filters.roles.has(index.files[i]!.role) && (!filters.cycles || scope.inCycle.has(i)));
    const cut = files.length > DRAWN;
    if (cut) {
      const near = new Set([picked, ...edges.flatMap((e) => (e.from === picked || e.to === picked ? [e.from, e.to] : []))]);
      files = files.filter((i) => near.has(i));
    }
    const shown = new Set(files);
    return { files, cut, edges: edges.filter((e) => shown.has(e.from) && shown.has(e.to)) };
  }, [index, scope, filters, picked]);

  const lost = useMemo(() => {
    const inside = new Set(scope.files);
    return index.unresolved.filter((u) => inside.has(u.file)).length;
  }, [index, scope]);
  const project = cwd.split(/[\\/]/).filter(Boolean).at(-1) ?? cwd;
  const nameOf = (p: string) => (p ? `${project}/${p}` : project);
  const symbols = useMemo(() => scope.files.reduce((sum, i) => sum + index.files[i]!.symbols.length, 0), [index, scope]);
  const name = file?.slice(file.lastIndexOf("/") + 1);
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="shrink-0 border-b border-line px-5 pt-3 text-[13px]">
        <div className="flex items-center gap-3">
          <h1 className="text-[15px] font-bold text-white">CodeGraph</h1>
          <p className="flex min-w-0 items-center text-dim">
            {packages.length > 1 ? (
              <select value={pack ?? WHOLE} onChange={(e) => choose(e.target.value)} aria-label="Package" className="field-sizing-content max-w-72 cursor-pointer rounded bg-bg text-dim outline-none hover:text-white">
                {packages.map((p) => (
                  <option key={p} value={p}>
                    {nameOf(p)}
                  </option>
                ))}
                <option value={WHOLE}>{project} (all)</option>
              </select>
            ) : (
              nameOf(pack ?? "")
            )}
            <span className="truncate whitespace-pre"> · {scope.files.length} files · {symbols} symbols · {scope.edges.length} relations</span>
            {lost > 0 && (
              <button onClick={() => setView("overview")} title="See which in the overview" className="ml-2 whitespace-nowrap text-yellow hover:underline">
                · {lost} imports not found
              </button>
            )}
          </p>
          <p role="status" className="ml-auto text-xs whitespace-nowrap text-dim">
            {error ? <span className="text-red">● {error}</span> : reading ? <span className="text-yellow">● reading</span> : <span className="text-green">● up to date</span>} · indexed {new Date(index.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" })}
          </p>
          <button onClick={onReset} title="Back to how it was when it opened: view, file, search, filters and zoom" className="rounded-lg border border-line px-3 py-1 text-xs whitespace-nowrap hover:bg-selected">
            Reset view
          </button>
          <button onClick={onRead} disabled={reading} title="Reads again what changed" className="rounded-lg border border-line px-3 py-1 text-xs hover:bg-selected disabled:opacity-40">
            Reindex
          </button>
        </div>
        <nav aria-label="Views" className="mt-1.5 flex gap-5">
          {VIEWS.map((v) => (
            <button key={v} aria-current={v === view ? "page" : undefined} onClick={() => setView(v)} className="border-b-2 border-transparent pb-1.5 text-dim capitalize hover:text-text aria-[current=page]:border-accent aria-[current=page]:font-bold aria-[current=page]:text-white">
              {v}
              {v === "cycles" && scope.cycles.length > 0 && <span className="text-red"> {scope.cycles.length}</span>}
            </button>
          ))}
        </nav>
      </div>
      <div className="flex min-h-0 flex-1">
        <Side
          index={index}
          scope={scope}
          picked={picked}
          query={query}
          onQuery={setQuery}
          onPick={(to) => (pick(to.file), to.line && open(to))}
          filters={filters}
          onFilters={setFilters}
          onKind={(k) => (setKind(k), setView("symbols"))}
        />
        {view === "graph" && (
          <div className="relative min-w-0 flex-1">
            {drawn.files.length ? <GraphDrawing key={`${pack ?? WHOLE}${drawn.cut ? file : ""}`} index={index} scope={scope} files={drawn.files} edges={drawn.edges} picked={picked} onPick={pick} /> : <Middle>The filters on the left hide every file.</Middle>}
          </div>
        )}
        {view === "impact" && (
          <div className="relative flex min-w-0 flex-1">
            {picked !== undefined && reach?.got ? <ImpactDrawing index={index} scope={scope} picked={picked} reached={reach.got.reached} onPick={pick} /> : <Middle>{reach?.error ?? "Following the imports…"}</Middle>}
          </div>
        )}
        {view === "symbols" && <Symbols index={index} scope={scope} query={query} kind={kind} onKind={setKind} onPick={pick} onSource={open} />}
        {view === "cycles" && <Cycles index={index} scope={scope} onPick={pick} />}
        {view === "overview" && <Overview index={index} scope={scope} onPick={pick} onSource={open} />}
        {picked !== undefined && (
          <Inspector
            index={index}
            scope={scope}
            file={picked}
            impact={reach?.got}
            reach={view === "impact"}
            onPick={pick}
            onSource={open}
            onAsk={() => {
              sessionStorage.setItem(DRAFT, `About ${index.files[picked]!.path}: `);
              push("/");
            }}
          />
        )}
      </div>
      <footer className="flex h-[30px] shrink-0 items-center gap-6 overflow-hidden border-t border-line px-5 text-xs whitespace-nowrap text-dim">
        {view === "graph" && (
          <>
            <Key color="var(--color-accent)">uses {name}</Key>
            <Key color="var(--color-teal)">{name} uses</Key>
            <span title="In the color of the file they leave from: module, component or test">
              <Key color="var(--color-blue)">between the others</Key>
            </span>
            <Key dashed>type only</Key>
            <span className="text-red">↻ in a cycle</span>
            <span>{drawn.cut ? `${scope.files.length} files: only ${name} and what it touches is drawn` : "the number is how many files use it"}</span>
          </>
        )}
        {view === "impact" && reach?.got && !reach.got.reached.length && <span>In green, what {name} uses: a change there may reach it.</span>}
        {view === "impact" && !!reach?.got?.reached.length && (
          <span>
            Changing <b className="text-white">{name}</b> may reach {reach.got.reached.length} of {index.files.length} files. Each line is the shortest path of what the code names.
          </span>
        )}
        {view === "symbols" && <span>“maybe” imports the whole file (*): whether it uses the symbol is not checked</span>}
        {view === "cycles" && <span>files that import each other, directly or through others; in Rust and Go this does no harm and is not looked for</span>}
        {view === "overview" && <span>counted in the code, without running it</span>}
      </footer>
      {source && <Source key={`${source.path}:${source.line}`} cwd={cwd} {...source} onClose={() => setSource(undefined)} />}
    </div>
  );
}

const Key = ({ color, dashed, children }: { color?: string; dashed?: boolean; children: ReactNode }) => (
  <span className="flex items-center gap-2">
    <span className={`w-5 border-t-2 ${dashed ? "border-dashed" : ""}`} style={{ borderColor: color ?? "currentColor" }} />
    {children}
  </span>
);
