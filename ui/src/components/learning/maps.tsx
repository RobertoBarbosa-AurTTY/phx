import { map as readMap, messageOf } from "@/lib/api";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { ContextMapData, ContextNode, Graph, MemoryMapData, MemoryNode, Subject } from "@/lib/graph";
import { LEVEL_COLOR, LEVEL_LABEL, type Level, levelOf } from "@/lib/learning";
import { ContextDetails, MEMORY_TYPE, MemoryDetails, SubjectDetails, tokens } from "./details";
import { GraphMap } from "./graph-map";
import { RuleDetails } from "./rule-details";

/** One per root, in fixed order; each root also has its name written on it. */
const COLORS = ["#338ced", "#e76624", "#00a888", "#9887ef", "#d28e05", "#e24d8b", "#0aac23"];
/** By kind, not by order: a kind keeps its color when another one is missing. */
const KIND_COLOR: Record<string, string> = {
  "Base fixa": "#7b8496",
  "Resumo do que veio antes": "#c9a27e",
  "Seus pedidos": "#e76624",
  Respostas: "#338ced",
  Raciocínio: "#9887ef",
  Arquivos: "#00a888",
  Comandos: "#d28e05",
  "Outras ferramentas": "#e24d8b",
  "Avisos do sistema": "#0aac23",
};
const DIM = "var(--color-dim)";
/** The user's rules, among the books. */
const RULE = "var(--color-white)";
const isRule = (n: Subject) => n.scope !== undefined;

interface Data {
  knowledge: Graph;
  memory: MemoryMapData;
  context: ContextMapData;
}
type Name = keyof Data;
const NAMES: Record<Name, string> = { knowledge: "conhecimento", memory: "memória", context: "contexto atual" };
const SAVED = "phx.learning.map";

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
const memoryColor = (n: MemoryNode) => (n.depth ? (MEMORY_TYPE[n.type ?? ""]?.color ?? DIM) : "var(--color-accent)");

/** The three maps in the same place: what is known (the user's rules and the books), what Claude and phx remember and what is in the context now. */
export function Maps({ version }: { version: number }) {
  const [name, setName] = useState<Name>();
  const [data, setData] = useState<Partial<Data>>({});
  const [errors, setErrors] = useState<Partial<Record<Name, string>>>({});
  const [byTest, setByTest] = useState(false);
  const [big, setBig] = useState(false);
  const [moving, setMoving] = useState(true);
  // Only the browser knows the last map used. The impulses start on even with "reduce motion", by the user's choice (see .lume in globals.css): the button pauses them.
  useEffect(() => {
    const saved = localStorage.getItem(SAVED);
    setName(saved && Object.hasOwn(NAMES, saved) ? (saved as Name) : "memory");
  }, []);

  const load = useCallback(async (map: Name) => {
    const fail = (error?: string) => setErrors((all) => ({ ...all, [map]: error }));
    fail();
    try {
      const body = await readMap(map);
      // The same data keeps the drawing as it is, with its zoom and the open node.
      setData((all) => (JSON.stringify(all[map]) === JSON.stringify(body) ? all : { ...all, [map]: body }));
    } catch (e) {
      fail(messageOf(e));
    }
  }, []);
  // Read when it is opened and when the user comes back to the window: memory and context change outside.
  useEffect(() => {
    if (!name) return;
    const read = () => void load(name);
    read();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [name, load, version]);

  const { knowledge, memory, context } = data;
  const books = useMemo(() => knowledge?.nodes.flatMap((n, i) => (n.depth || isRule(n) ? [] : [i])) ?? [], [knowledge]);
  const subjectColor = useCallback(
    (n: Subject) => (isRule(n) ? RULE : byTest ? LEVEL_COLOR[levelOf(n.tested ? n.right / n.tested : undefined)] : (COLORS[books.indexOf(n.book)] ?? DIM)),
    [books, byTest],
  );
  const contextColor = useCallback((n: ContextNode) => KIND_COLOR[context?.nodes[n.book]?.title ?? ""] ?? DIM, [context]);

  const shown = name ?? "memory";
  const tabs = (
    <>
      <h2 className="sr-only">Mapa: {NAMES[shown]}</h2>
      <div role="group" aria-label="Qual mapa" className="flex w-fit flex-wrap rounded border border-line p-0.5">
        {(Object.keys(NAMES) as Name[]).map((n) => (
          <button
            key={n}
            aria-pressed={n === name}
            onClick={() => {
              setName(n);
              localStorage.setItem(SAVED, n);
            }}
            className="rounded-sm px-2.5 py-1 font-bold text-dim hover:text-text aria-pressed:bg-selected aria-pressed:text-white"
          >
            {NAMES[n]}
          </button>
        ))}
      </div>
    </>
  );
  const common = { error: errors[shown] ?? "", onReload: () => void load(shown), tabs, big, setBig, moving, setMoving };

  if (shown === "memory") {
    const all = memory?.nodes.filter((n) => n.depth === 1) ?? [];
    const projects = memory?.nodes.filter((n) => !n.depth).length ?? 0;
    return (
      <GraphMap
        key="memory"
        {...common}
        data={memory}
        noun="memória"
        note={memory ? `${plural(all.length, "memória", "memórias")} em ${plural(projects, "projeto", "projetos")} · ${plural(memory.same.length, "ligação", "ligações")}` : "o que o Claude e o phx guardam entre as conversas"}
        empty="Nenhuma memória guardada ainda."
        colorOf={memoryColor}
        legend={[{ color: "var(--color-accent)", text: "pasta" }, ...Object.entries(MEMORY_TYPE).flatMap(([type, l]) => (all.some((n) => n.type === type) ? [l] : []))]}
        details={(id, onOpen) => <MemoryDetails data={memory!} id={id} colorOf={memoryColor} onOpen={onOpen} />}
      />
    );
  }
  if (shown === "context") {
    const now = context?.conversation;
    return (
      <GraphMap
        key="context"
        {...common}
        data={context}
        noun="item"
        note={now ? `${now.title} · ${now.folder} · ${tokens(now.tokens)} tokens` : "o que ocupa o contexto da última conversa"}
        empty="Nenhuma conversa com resposta ainda."
        colorOf={contextColor}
        legend={context?.nodes.flatMap((n) => (n.depth ? [] : [{ color: contextColor(n), text: `${n.title} ≈ ${tokens(n.tokens)}` }])) ?? []}
        details={(id, onOpen) => <ContextDetails data={context!} id={id} colorOf={contextColor} onOpen={onOpen} />}
      />
    );
  }
  const rules = knowledge?.nodes.filter((n) => isRule(n) && n.depth).length ?? 0;
  const subjects = knowledge?.nodes.filter((n) => !isRule(n)).length ?? 0;
  const across = knowledge?.same.filter(([a, b]) => knowledge.nodes[a]!.book !== knowledge.nodes[b]!.book).length ?? 0;
  return (
    <GraphMap
      key="knowledge"
      {...common}
      data={knowledge}
      noun="assunto"
      note={knowledge ? `${plural(rules, "regra", "regras")} · ${plural(subjects, "assunto", "assuntos")} dos livros · ${across} ligações entre livros` : "como você quer o trabalho e o que está nos livros"}
      empty="Nenhuma regra ainda, nem livro indexado. Diga numa conversa como você quer o trabalho (“sempre…”, “nunca…”) e ele aprende."
      colorOf={subjectColor}
      legend={[
        ...(rules ? [{ color: RULE, text: "suas regras" }] : []),
        ...(byTest
          ? (["good", "mid", "bad", "none"] as Level[]).map((l) => ({ color: LEVEL_COLOR[l], text: l === "none" ? LEVEL_LABEL[l] : `a busca acha ${LEVEL_LABEL[l]}` }))
          : books.map((b, i) => ({ color: COLORS[i] ?? DIM, text: knowledge!.nodes[b]!.title }))),
      ]}
      details={(id, onOpen) =>
        isRule(knowledge!.nodes[id]!) ? (
          <RuleDetails key={id} data={knowledge!} id={id} onOpen={onOpen} onChange={() => void load("knowledge")} />
        ) : (
          <SubjectDetails data={knowledge!} id={id} colorOf={subjectColor} onOpen={onOpen} />
        )
      }
      tools={
        <div role="group" aria-label="Cor dos pontos" className="flex rounded border border-line p-0.5">
          {(["livro", "teste"] as const).map((c) => (
            <button key={c} aria-pressed={(c === "teste") === byTest} onClick={() => setByTest(c === "teste")} className="rounded-sm px-2 py-0.5 text-dim hover:text-text aria-pressed:bg-selected aria-pressed:text-white">
              {c}
            </button>
          ))}
        </div>
      }
    />
  );
}
