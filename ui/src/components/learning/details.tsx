import type { ReactNode } from "react";
import { type ContextNode, type MapData, type MapNode, type MemoryNode, strength, type Subject } from "@/lib/graph";
import { pct } from "@/lib/learning";
import { Icon } from "../icons";

interface DetailsProps<N extends MapNode> {
  data: MapData<N>;
  id: number;
  colorOf: (n: N) => string;
  onOpen: (id: number | undefined) => void;
}
const LINK = "block w-full rounded px-2 py-1.5 text-left hover:bg-selected";
export const tokens = (n: number) => (n < 1000 ? String(n) : `${(n / 1000).toLocaleString("pt-BR", { maximumFractionDigits: n < 10_000 ? 1 : 0 })} mil`);

export function Sheet({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  return (
    <aside aria-label={title} className="absolute inset-x-0 bottom-0 max-h-[60%] overflow-y-auto rounded-box border border-line bg-raised p-3 text-xs shadow-xl shadow-black/50 sm:inset-y-0 sm:right-0 sm:left-auto sm:max-h-none sm:w-[19rem]">
      <div className="flex items-start gap-2">
        <h3 className="min-w-0 flex-1 text-[13px] font-bold break-words text-white">{title}</h3>
        <button aria-label="Fechar" onClick={onClose} className="group rounded p-1 hover:bg-selected">
          <Icon name="close" glow="red" className="size-3.5" />
        </button>
      </div>
      {children}
    </aside>
  );
}

function Row({ color, title, side, note, onClick }: { color: string; title: string; side?: string; note?: string; onClick: () => void }) {
  return (
    <button className={LINK} onClick={onClick}>
      <span className="flex items-baseline gap-2">
        <span className="size-2 shrink-0 rounded-full" style={{ background: color }} />
        <span className="min-w-0 flex-1 break-words text-white">{title}</span>
        {side && <span className="shrink-0 text-dim">{side}</span>}
      </span>
      {note && <span className="block pl-4 text-dim">{note}</span>}
    </button>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="mt-4">
      <h4 className="font-bold text-accent">{title}</h4>
      {children}
    </div>
  );
}

export function SubjectDetails({ data: graph, id, colorOf, onOpen }: DetailsProps<Subject>) {
  const n = graph.nodes[id]!;
  const same = graph.same
    .filter(([a, b]) => a === id || b === id)
    .map(([a, b, similarity, words]) => ({ id: a === id ? b : a, similarity, words }))
    .sort((a, b) => b.similarity - a.similarity);
  const groups = [
    { title: "em outros livros", list: same.filter((s) => graph.nodes[s.id]!.book !== n.book) },
    { title: "neste livro, longe daqui", list: same.filter((s) => graph.nodes[s.id]!.book === n.book) },
  ].filter((g) => g.list.length);
  const up = graph.tree.find(([, c]) => c === id)?.[0];
  const inside = graph.tree.filter(([p]) => p === id).map(([, c]) => c);

  return (
    <Sheet title={n.title} onClose={() => onOpen(undefined)}>
      <p className="mt-1 text-dim">
        {n.depth > 0 && `${graph.nodes[n.book]!.title} · `}páginas {n.from} a {n.to}
      </p>
      {n.text && <p className="mt-2 border-l-2 border-line pl-2 text-text">{n.text}…</p>}
      <p className="mt-2 text-dim">{n.tested ? `a busca acertou ${n.right} de ${n.tested} perguntas de teste (${pct(n.right / n.tested)})` : "nenhuma pergunta de teste sobre isto"}</p>

      {groups.map((g) => (
        <div key={g.title} className="mt-4">
          <h4 className="font-bold text-accent">{g.title}</h4>
          {g.list.map((s) => {
            const other = graph.nodes[s.id]!;
            return <Row key={s.id} color={colorOf(other)} title={other.title} side={strength(s.similarity)} note={s.words.join(" · ")} onClick={() => onOpen(s.id)} />;
          })}
        </div>
      ))}
      {!groups.length && n.depth > 0 && <p className="mt-4 text-dim">Nenhum assunto parecido o bastante em outro lugar.</p>}

      {(up !== undefined || inside.length > 0) && (
        <div className="mt-4">
          <h4 className="font-bold text-accent">no sumário</h4>
          {up !== undefined && (
            <button className={LINK} onClick={() => onOpen(up)}>
              <span className="text-dim">↑</span> {graph.nodes[up]!.title}
            </button>
          )}
          {inside.map((c) => (
            <button key={c} className={LINK} onClick={() => onOpen(c)}>
              <span className="text-dim">↳</span> {graph.nodes[c]!.title}
            </button>
          ))}
        </div>
      )}
    </Sheet>
  );
}

export const MEMORY_TYPE: Record<string, { color: string; text: string }> = {
  user: { color: "var(--color-green)", text: "sobre você" },
  feedback: { color: "var(--color-yellow)", text: "como trabalhar com você" },
  project: { color: "var(--color-blue)", text: "projeto" },
  reference: { color: "var(--color-purple)", text: "referência" },
  estado: { color: "var(--color-red)", text: "onde paramos" },
  conversa: { color: "var(--color-text)", text: "conversa" },
};

export function MemoryDetails({ data, id, colorOf, onOpen }: DetailsProps<MemoryNode>) {
  const n = data.nodes[id]!;
  const up = data.tree.find(([, c]) => c === id)?.[0];
  const inside = data.tree.filter(([p]) => p === id).map(([, c]) => c);
  const related = data.same.filter(([a, b]) => a === id || b === id).map(([a, b, , why]) => ({ id: a === id ? b : a, why }));
  return (
    <Sheet title={n.title} onClose={() => onOpen(undefined)}>
      <p className="mt-1 break-all text-dim">{n.path}</p>
      {n.depth === 1 && (
        <p className="mt-1 text-dim">
          {n.type && `${MEMORY_TYPE[n.type]?.text ?? n.type} · `}mudou em {new Date(n.changed!).toLocaleDateString("pt-BR")}
        </p>
      )}
      {n.text && <p className="mt-2 border-l-2 border-line pl-2 break-words whitespace-pre-line text-text">{n.text}</p>}
      {n.depth === 1 && n.listed === false && <p className="mt-2 text-yellow">Fora do MEMORY.md: o Claude não vê que ela existe ao começar uma conversa.</p>}
      {related.length > 0 && (
        <Group title="ligada a">
          {related.map((r) => (
            <Row key={r.id} color={colorOf(data.nodes[r.id]!)} title={data.nodes[r.id]!.title} side={data.nodes[r.id]!.book === n.book ? undefined : data.nodes[data.nodes[r.id]!.book]!.title} note={r.why.join(" · ")} onClick={() => onOpen(r.id)} />
          ))}
        </Group>
      )}
      {inside.length > 0 && (
        <Group title={n.depth ? "o que ela diz" : "memórias"}>
          {inside.map((c) => (
            <Row key={c} color={colorOf(data.nodes[c]!)} title={data.nodes[c]!.title} onClick={() => onOpen(c)} />
          ))}
        </Group>
      )}
      {up !== undefined && (
        <Group title="faz parte de">
          <Row color={colorOf(data.nodes[up]!)} title={data.nodes[up]!.title} onClick={() => onOpen(up)} />
        </Group>
      )}
    </Sheet>
  );
}

export function ContextDetails({ data, id, colorOf, onOpen }: DetailsProps<ContextNode>) {
  const n = data.nodes[id]!;
  const total = data.nodes.reduce((sum, m) => sum + (m.depth ? 0 : m.tokens), 0);
  const bySize = (ids: number[]) => ids.sort((a, b) => data.nodes[b]!.tokens - data.nodes[a]!.tokens);
  const groups = [
    { title: "do maior para o menor", list: bySize(data.tree.filter(([p]) => p === id).map(([, c]) => c)) },
    { title: "veio por causa de", list: data.same.filter(([, b]) => b === id).map(([a]) => a) },
    { title: "o que trouxe para o contexto", list: bySize(data.same.filter(([a]) => a === id).map(([, b]) => b)) },
  ].filter((g) => g.list.length);
  return (
    <Sheet title={n.title} onClose={() => onOpen(undefined)}>
      <p className="mt-1 text-dim">
        {n.depth > 0 && `${data.nodes[n.book]!.title} · `}≈ {tokens(n.tokens)} tokens ({pct(n.tokens / (total || 1))})
      </p>
      {n.depth > 0 && n.times > 1 && <p className="mt-1 text-dim">entrou {n.times} vezes</p>}
      {n.text && <p className="mt-2 border-l-2 border-line pl-2 break-words text-text">{n.text}</p>}
      {groups.map((g) => (
        <Group key={g.title} title={g.title}>
          {g.list.map((i) => (
            <Row key={i} color={colorOf(data.nodes[i]!)} title={data.nodes[i]!.title} side={tokens(data.nodes[i]!.tokens)} onClick={() => onOpen(i)} />
          ))}
        </Group>
      ))}
    </Sheet>
  );
}
