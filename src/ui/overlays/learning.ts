/**
 * The learning panel (/learning), full screen like the book reader: is phx getting better, and where?
 * Keys in input/learning.ts; the numbers come from lib/learning.ts.
 *
 * One panel has the focus and a selection, whose detail shows under the panels. A small terminal
 * shows only the focused panel.
 */
import { GOOD, levelOf, TASK_TYPES, type LearningSummary, type Level, type TaskType } from "../../lib/learning.js";
import { Canvas } from "../../text/canvas.js";
import { type Row, type Seg, fit, segsWidth, truncateSegs } from "../../text/segments.js";
import type { Theme } from "../../theme.js";
import type { Overlay } from "../app/types.js";
import type { OverlayContext } from "./context.js";
import { usd } from "../../lib/format.js";

export type Learning = Extract<Overlay, { kind: "learning" }>;
export const PANELS = ["curve", "models", "map"] as const;
export type Panel = (typeof PANELS)[number];

const TYPE_LABEL: Record<TaskType, string> = { code: "código", summary: "resumo", extraction: "extração", reasoning: "raciocínio", books: "livros" };
const ICON: Record<Level, string> = { good: "✓", mid: "!", bad: "✗", none: "?" };
const LEVEL_LABEL: Record<Level, string> = { good: "80% ou mais", mid: "50 a 79%", bad: "abaixo de 50%", none: "sem teste" };
/** Weeks and books that fit a panel. */
const MAX_WEEKS = 12;
/** Centre of each cluster, as fractions of the map: up to five books, then up to eight. */
const FEW: [number, number][] = [[0.25, 0.22], [0.75, 0.22], [0.25, 0.68], [0.75, 0.68], [0.5, 0.9]];
const MANY: [number, number][] = [[0.18, 0.2], [0.5, 0.2], [0.82, 0.2], [0.18, 0.55], [0.5, 0.55], [0.82, 0.55], [0.3, 0.87], [0.7, 0.87]];

const pct = (v: number) => `${Math.round(v * 100)}%`;
const cut = (s: string, n: number) => (s.length > n ? `${s.slice(0, Math.max(0, n - 1))}…` : s);
const day = (week: string) => `${week.slice(8, 10)}/${week.slice(5, 7)}`;
const short = (title: string) => title.split(":")[0]!;
const mix = (a: string, b: string, t: number) =>
  `#${[1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - t) + parseInt(b.slice(i, i + 2), 16) * t).toString(16).padStart(2, "0")).join("")}`;
const levelColor = (l: Level, t: Theme) => ({ good: t.green, mid: t.yellow, bad: t.red, none: t.dim })[l];

/** The weeks the curve shows, and the models of the table (the recommended ones first). */
export const shownWeeks = (s: LearningSummary) => s.weeks.slice(-MAX_WEEKS);
export function shownModels(s: LearningSummary): string[] {
  const wins = (m: string) => Object.values(s.best).filter((b) => b === m).length;
  return [...s.models].sort((a, b) => wins(b) - wins(a));
}
export const shownBooks = (s: LearningSummary) => s.books.slice(0, s.books.length <= FEW.length ? FEW.length : MANY.length);

/** A box of exactly `w` × `h`; the focused one has the accent border. */
function box(title: string, body: Row[], w: number, h: number, t: Theme, o: { focused?: boolean; right?: string; action?: string } = {}): Row[] {
  const edge = o.focused ? t.accent : t.line;
  const right: Seg[] = o.right ? [{ text: ` ${o.right} `, fg: t.dim }] : [];
  const head = truncateSegs([{ text: ` ${title} `, fg: o.focused ? t.accent : t.white, bold: true }], w - 4 - segsWidth(right));
  return [
    { segs: [{ text: "╭─", fg: edge }, ...head, { text: "─".repeat(Math.max(0, w - 4 - segsWidth(head) - segsWidth(right))), fg: edge }, ...right, { text: "─╮", fg: edge }] },
    ...Array.from({ length: h - 2 }, (_, i): Row => ({ segs: [{ text: "│ ", fg: edge }, ...fit(body[i]?.segs ?? [], w - 4), { text: " │", fg: edge }] })),
    { segs: [{ text: `╰${"─".repeat(w - 2)}╯`, fg: edge }] },
  ].map((r) => ({ segs: r.segs.map((s) => (s.action || !o.action ? s : { ...s, action: o.action })) }));
}

/** Blocks of the same height side by side. */
const beside = (blocks: Row[][], gap = 1): Row[] =>
  blocks[0]!.map((_, i) => ({ segs: blocks.flatMap((b, k) => [...(k ? [{ text: " ".repeat(gap) }] : []), ...b[i]!.segs]) }));

interface Tile {
  label: string;
  value: string;
  note: string;
  /** Whether the note is good news; undefined when it is neither. */
  good?: boolean;
}

function tiles(s: LearningSummary): Tile[] {
  const first = s.weeks[0];
  const last = s.weeks.at(-1);
  const trend = first && last && first !== last;
  const points = trend ? Math.round((last.accuracy - first.accuracy) * 100) : 0;
  const costs = trend && first.costPerRight !== undefined && last.costPerRight !== undefined && first.costPerRight !== last.costPerRight;
  return [
    {
      label: "ACERTO NO TESTE FIXO",
      value: last ? pct(last.accuracy) : "–",
      note: !last ? "ainda sem medição" : !trend ? "primeira semana medida" : points ? `${points > 0 ? "▲" : "▼"} ${Math.abs(points)} pontos desde ${day(first.week)}` : `igual a ${day(first.week)}`,
      good: points ? points > 0 : undefined,
    },
    {
      label: "CUSTO POR TAREFA CERTA",
      value: last?.costPerRight === undefined ? "–" : usd(last.costPerRight),
      note: costs ? `${last.costPerRight! < first.costPerRight! ? "▼" : "▲"} era ${usd(first.costPerRight!)} em ${day(first.week)}` : last ? "a preço de API" : "ainda sem medição",
      good: costs ? last.costPerRight! < first.costPerRight! : undefined,
    },
    {
      label: "ERROS REPETIDOS",
      value: s.repeated ? String(s.repeated.length) : "–",
      note: !s.repeated ? "precisa de duas semanas" : s.repeated.length ? s.repeated.join(", ") : "nenhuma falha se repetiu",
      good: s.repeated ? !s.repeated.length : undefined,
    },
  ];
}

const centre = (lines: { text: string; fg: string; bold?: boolean }[], w: number, h: number): Row[] => {
  const top = Math.max(0, Math.floor((h - lines.length) / 2));
  return [
    ...Array.from({ length: top }, (): Row => ({ segs: [] })),
    ...lines.map((l): Row => ({ segs: [{ text: " ".repeat(Math.max(0, Math.floor((w - l.text.length) / 2))) }, l] })),
  ];
};

function curve(o: Learning, w: number, h: number, t: Theme): Row[] {
  const weeks = shownWeeks(o.summary);
  if (!weeks.length) return centre([{ text: "Nenhuma medição ainda.", fg: t.dim }, { text: "r mede agora", fg: t.accent, bold: true }], w, h);
  const c = new Canvas(w, h);
  const left = 6;
  const top = 2;
  const bottom = h - 2;
  const floor = Math.min(0.4, Math.floor(Math.min(...weeks.map((x) => x.low)) * 5) / 5);
  const col = (i: number) => (weeks.length === 1 ? Math.round((left + w) / 2) : Math.round(left + 3 + (i * (w - left - 11)) / (weeks.length - 1)));
  const row = (v: number) => Math.round(bottom - 1 - ((v - floor) / (1 - floor)) * (bottom - 1 - top));
  const x = (i: number) => col(i) * 2 + 1;
  const y = (v: number) => row(v) * 4 + 2;
  for (let v = floor; v <= 1.001; v += 0.2) {
    c.line(left * 2, y(v), c.w - 1, y(v), t.line, 0, 2);
    c.text(0, row(v), pct(v).padStart(4), { fg: t.dim });
  }
  // The chance band, as a tint behind the line.
  const tint = mix(t.bg, t.accent, 0.16);
  for (let i = 0; i + 1 < weeks.length; i++) {
    for (let k = col(i); k <= col(i + 1); k++) {
      const f = (k - col(i)) / (col(i + 1) - col(i));
      const at = (key: "low" | "high") => row(weeks[i]![key] * (1 - f) + weeks[i + 1]![key] * f);
      for (let r = at("high"); r <= at("low"); r++) c.background(k, r, tint);
    }
  }
  weeks.forEach((wk, i) => {
    if (!wk.events.length) return;
    for (let r = 1; r < bottom; r++) c.text(col(i), r, "┊", { fg: t.dim });
    const label = cut(wk.events[0]!, 24) + (wk.events.length > 1 ? ` +${wk.events.length - 1}` : "");
    c.text(i ? Math.max(0, col(i) - label.length - 1) : col(i) + 2, i % 2, label, { fg: t.yellow });
  });
  for (let i = 0; i + 1 < weeks.length; i++) for (const d of [0, 1]) c.line(x(i), y(weeks[i]!.accuracy) + d, x(i + 1), y(weeks[i + 1]!.accuracy) + d, t.accent, 2);
  const chosen = Math.min(o.week, weeks.length - 1);
  weeks.forEach((wk, i) => {
    const sel = i === chosen;
    const action = `learnweek:${i}`;
    c.text(col(i), row(wk.accuracy), sel ? "◉" : "●", { fg: sel ? t.white : t.accent, bold: true, action });
    c.text(col(i) - 2, h - 1, day(wk.week), { fg: sel ? t.white : t.dim, bold: sel, action });
    if (sel || i === 0 || i === weeks.length - 1) {
      const under = row(wk.accuracy) <= top;
      c.text(col(i) + 2, row(wk.accuracy) + (weeks.length === 1 ? 0 : under ? 1 : -1), pct(wk.accuracy), { fg: t.white, bold: true });
    }
  });
  return c.toRows();
}

function table(o: Learning, w: number, h: number, t: Theme): Row[] {
  const s = o.summary;
  const models = shownModels(s);
  if (!models.length) return centre([{ text: "Nenhum modelo medido ainda.", fg: t.dim }, { text: "r mede o Sonnet", fg: t.accent, bold: true }], w, h);
  const nameW = Math.min(22, Math.floor(w * 0.24));
  const cellW = Math.floor((w - nameW) / TASK_TYPES.length) - 1;
  const mid = (text: string, n: number) => {
    const l = Math.max(0, Math.floor((n - text.length) / 2));
    return fit([{ text: " ".repeat(l) + text }], n).map((x) => x.text).join("");
  };
  const out: Row[] = [{ segs: [{ text: " ".repeat(nameW) }, ...TASK_TYPES.map((type): Seg => ({ text: `${mid(cut(TYPE_LABEL[type], cellW), cellW)} `, fg: t.text }))] }];
  // Two rows a model, plus a blank one when all of them fit that way.
  const each = models.length * 3 <= h - 1 ? 3 : 2;
  const room = Math.max(1, Math.floor((h - 1) / each));
  const sel = Math.min(o.model, models.length - 1);
  const start = Math.max(0, Math.min(sel - room + 1, models.length - room));
  models.slice(start, start + room).forEach((m, k) => {
    const i = start + k;
    const cells = Object.values(s.cells[m]!);
    const cost = cells.reduce((n, c) => n + c.cost * c.n, 0) / cells.reduce((n, c) => n + c.n, 0);
    const line = (name: string, style: Partial<Seg>, text: (type: TaskType) => string): Row => ({
      segs: [
        ...fit([{ text: cut(name, nameW - 1), ...style }], nameW),
        ...TASK_TYPES.flatMap((type, j): Seg[] => {
          const c = s.cells[m]![type];
          const here = o.panel === "models" && i === sel && j === o.type;
          const bg = here ? t.white : c ? mix(t.selected, t.accent, c.rate) : t.panel;
          return [{ text: mid(text(type), cellW), bg, fg: here || (c && c.rate > 0.75) ? t.bg : t.white, bold: true, action: `learncell:${i}:${j}` }, { text: " " }];
        }),
      ],
    });
    out.push(
      line(m.replace(/^ollama:/, ""), { fg: t.white, bold: true }, (type) => (s.cells[m]![type] ? pct(s.cells[m]![type]!.rate) : "–")),
      line(m.startsWith("ollama:") ? "local, grátis" : `${usd(cost)} por tarefa`, { fg: t.dim }, (type) => (s.best[type] === m ? "◆ recomendado".slice(0, cellW >= 13 ? 13 : 1) : "")),
    );
    if (each === 3) out.push({ segs: [] });
  });
  return out;
}

function map(o: Learning, w: number, h: number, t: Theme): Row[] {
  const s = o.summary;
  const books = shownBooks(s);
  if (!books.length) return centre([{ text: "Nenhum livro indexado.", fg: t.dim }, { text: "knowledge/setup.sh", fg: t.accent, bold: true }], w, h);
  const c = new Canvas(w, h - 1);
  const places = s.books.length <= FEW.length ? FEW : MANY;
  const size = places === FEW ? Math.min(c.w * 0.23, c.h * 0.2) : Math.min(c.w * 0.15, c.h * 0.15);
  const spots = books.map((b, i) => {
    const cx = places[i]![0] * c.w;
    const cy = places[i]![1] * c.h;
    const n = b.sections.length;
    const radius = Math.max(9, size * Math.sqrt(n / 84));
    return {
      cx,
      cy,
      bottom: Math.floor((cy + (n > 4 ? radius : 4)) / 4) + 1,
      dots: b.sections.map((_, k): [number, number] => {
        const r = 7 + (radius - 7) * Math.sqrt((k + 0.5) / n);
        // The golden angle spreads the dots evenly; the same book always looks the same.
        return [cx + r * Math.cos(k * 2.39996), cy + r * Math.sin(k * 2.39996)];
      }),
    };
  });
  for (const [a, i, b, j] of s.links) {
    const p = spots[a]?.dots[i];
    const q = spots[b]?.dots[j];
    if (p && q) c.line(p[0], p[1], q[0], q[1], mix(t.bg, t.dim, 0.45), 0, 2);
  }
  const grey = mix(t.bg, t.dim, 0.85);
  const sel = Math.min(o.book, books.length - 1);
  books.forEach((b, i) => {
    b.sections.forEach((_, k) => {
      const [x, y] = spots[i]!.dots[k]!;
      const level = b.levels[k]!;
      const action = `learndot:${i}:${k}`;
      if (level === "none") for (const [dx, dy] of [[0, 0], [1, 0], [0, 1], [1, 1]] as const) c.dot(x + dx, y + dy, grey, 1, action);
      else c.text(Math.floor(x / 2), Math.floor(y / 4), "●", { fg: levelColor(level, t), action });
    });
  });
  books.forEach((b, i) => {
    const { cx, cy, bottom } = spots[i]!;
    const level = levelOf(b.rate);
    const here = o.panel === "map" && i === sel;
    c.text(Math.floor(cx / 2) - 1, Math.floor(cy / 4), ` ${ICON[level]} `, { fg: t.bg, bg: levelColor(level, t), bold: true, action: `learnbook:${i}` });
    const label = ` ${cut(short(b.title), Math.floor(w * (places === FEW ? 0.34 : 0.2)))} · ${b.rate === undefined ? LEVEL_LABEL.none : pct(b.rate)} `;
    const at = Math.max(0, Math.min(w - label.length, Math.round(cx / 2 - label.length / 2)));
    c.text(at, Math.min(h - 2, bottom), label, { fg: here ? t.bg : t.white, bg: here ? t.accent : t.selected, bold: here, action: `learnbook:${i}` });
  });
  if (o.panel === "map") {
    const [x, y] = spots[sel]!.dots[Math.min(o.dot, spots[sel]!.dots.length - 1)]!;
    c.text(Math.floor(x / 2), Math.floor(y / 4), "◉", { fg: t.white, bold: true });
  }
  const legend = (["good", "mid", "bad", "none"] as Level[]).flatMap((l): Seg[] => [{ text: `${ICON[l]} `, fg: levelColor(l, t), bold: true }, { text: `${LEVEL_LABEL[l]}   `, fg: t.dim }]);
  return [...c.toRows(), { segs: legend }];
}

/** What the selection of the focused panel says. */
export function detail(o: Learning): string {
  const s = o.summary;
  if (o.panel === "curve") {
    const w = shownWeeks(s)[Math.min(o.week, shownWeeks(s).length - 1)];
    if (!w) return "a curva mostra o acerto nas mesmas tarefas, semana a semana";
    const range = w.runs > 1 ? ` · de ${pct(w.low)} a ${pct(w.high)} em ${w.runs} repetições` : "";
    return `semana de ${day(w.week)}: ${pct(w.accuracy)}${range}${w.costPerRight === undefined ? "" : ` · ${usd(w.costPerRight)} por acerto`}${w.events.length ? ` · mudou: ${w.events.join(", ")}` : ""}`;
  }
  if (o.panel === "models") {
    const m = shownModels(s)[Math.min(o.model, s.models.length - 1)];
    const type = TASK_TYPES[o.type]!;
    if (!m) return "compara modelos nas mesmas tarefas";
    const c = s.cells[m]![type];
    if (!c) return `${m} ainda não foi medido em ${TYPE_LABEL[type]}`;
    const best = s.best[type];
    return `${m} em ${TYPE_LABEL[type]}: ${pct(c.rate)} de ${c.n} execuções · ${usd(c.cost)} cada · ${best === m ? "o mais barato com 80% ou mais" : best ? `recomendado: ${best}` : "nenhum modelo chega a 80%"}`;
  }
  const b = shownBooks(s)[Math.min(o.book, s.books.length - 1)];
  if (!b) return "o mapa mostra onde a busca nos livros acerta e erra";
  const k = Math.min(o.dot, b.sections.length - 1);
  const said: Record<Level, string> = { good: "a busca acha", mid: "a busca acha só parte", bad: "a busca NÃO acha", none: "nenhuma pergunta de teste chega aqui" };
  return `${short(b.title)}, páginas ${b.sections[k]!.from} a ${b.sections[k]!.to}: ${said[b.levels[k]!]} · ⏎ abre a página`;
}

/** The weakest measured point turned into something to do; what was never measured comes first. */
export function nextStep(s: LearningSummary): string {
  if (!s.weeks.length) return "faça a primeira medição: sem ela não há como ver melhora";
  if (s.books.length && s.books.every((b) => b.rate === undefined)) return "teste a busca nos livros para colorir o mapa: knowledge/.venv/bin/python -m phx_knowledge.cli eval";
  const weak: { text: string; rate: number }[] = [];
  for (const b of s.books) if (b.rate !== undefined && b.rate < GOOD) weak.push({ text: `${short(b.title)} está em ${pct(b.rate)}: a busca não acha as páginas certas`, rate: b.rate });
  for (const type of TASK_TYPES) {
    const rates = Object.values(s.cells).flatMap((c) => (c[type] ? [c[type].rate] : []));
    if (rates.length && Math.max(...rates) < GOOD) weak.push({ text: `${TYPE_LABEL[type]} está em ${pct(Math.max(...rates))}: mude o prompt ou teste outro modelo`, rate: Math.max(...rates) });
  }
  weak.sort((a, b) => a.rate - b.rate);
  if (weak[0]) return weak[0].text;
  if (s.weeks.at(-1)!.accuracy === 1) return "100% no teste: crie tarefas mais difíceis, senão não há melhora para ver";
  const untested = s.books.find((b) => b.rate === undefined);
  if (untested) return `${short(untested.title)} não tem teste: escreva perguntas em knowledge/eval/questions.jsonl`;
  return "tudo acima de 80%: meça de novo depois da próxima mudança";
}

export function learningRows(o: Learning, ctx: OverlayContext): Row[] {
  const { t, chatW: w, chatH: h } = ctx;
  const s = o.summary;
  const all = w >= 120 && h >= 34;
  const heads: Record<Panel, { title: string; right: string; draw: typeof curve }> = {
    curve: { title: "CURVA DE APRENDIZADO", right: s.model ? `${s.model} · ${s.tasks} tarefas fixas` : "", draw: curve },
    models: { title: "QUEM RESOLVE O QUÊ", right: "% de acerto", draw: table },
    map: { title: "MAPA DE CONHECIMENTO", right: w >= 170 || !all ? "a busca acha a página certa?" : "", draw: map },
  };
  const panel = (p: Panel, pw: number, ph: number) => box(heads[p].title, heads[p].draw(o, pw - 4, ph - 2, t), pw, ph, t, { focused: o.panel === p, right: heads[p].right, action: `learnpanel:${p}` });
  const tone = (x: Tile) => (x.good === undefined ? t.dim : x.good ? t.green : t.red);

  const rows: Row[] = [];
  const foot = 3;
  if (all) {
    const tw = Math.floor((w - 2) / 3);
    rows.push(...beside(tiles(s).map((x, i) => {
      const bw = i === 2 ? w - 2 - tw * 2 : tw;
      return box(x.label, [{ segs: [{ text: x.value, fg: t.white, bold: true }, { text: `   ${x.note}`, fg: tone(x) }] }], bw, 3, t);
    })));
    const body = h - rows.length - foot;
    const lw = Math.floor(w * 0.54);
    const th = Math.min(Math.floor(body * 0.45), 3 + Math.max(3, Math.min(4, s.models.length)) * 3);
    rows.push(...beside([[...panel("curve", lw, body - th), ...panel("models", lw, th)], panel("map", w - lw - 1, body)]));
  } else {
    rows.push({ segs: tiles(s).flatMap((x, i): Seg[] => [{ text: i ? "  ·  " : "", fg: t.dim }, { text: `${x.label.toLowerCase()} `, fg: t.dim }, { text: x.value, fg: t.white, bold: true }]) });
    rows.push({ segs: PANELS.flatMap((p, i): Seg[] => [{ text: ` ${i + 1} ${heads[p].title.toLowerCase()} `, fg: o.panel === p ? t.bg : t.dim, bg: o.panel === p ? t.accent : t.selected, action: `learnpanel:${p}` }, { text: " " }]) });
    rows.push(...panel(o.panel, w, Math.max(6, h - rows.length - foot)));
  }

  rows.push({ segs: [{ text: "▸ ", fg: t.accent }, { text: detail(o), fg: t.white }] });
  rows.push({
    segs: o.bench
      ? [{ text: `${ctx.spinner} medindo: `, fg: t.yellow, bold: true }, { text: o.bench, fg: t.text }]
      : o.confirm
        ? [{ text: "medir agora? ", fg: t.yellow, bold: true }, { text: "50 chamadas curtas no Sonnet, alguns minutos, usa seu plano do Claude · r confirma · qualquer outra tecla cancela", fg: t.text }]
        : [{ text: "próximo passo: ", fg: t.accent, bold: true }, { text: nextStep(s), fg: t.text }],
  });
  const arrows = o.panel === "map" ? "↑↓ livro · ←→ trecho · n próximo erro · ⏎ abre" : o.panel === "models" ? "↑↓ modelo · ←→ tarefa" : `←→ semana${s.models.length > 1 ? " · m modelo" : ""}`;
  rows.push({
    segs: [
      { text: o.bench ? " medindo… " : " r medir agora ", fg: o.bench ? t.dim : t.bg, bg: o.bench ? t.selected : t.accent, bold: true, action: "learnbench" },
      { text: `  tab painel · ${arrows} · esc volta ao chat`, fg: t.dim },
    ],
  });
  return rows.map((r) => ({ ...r, segs: truncateSegs(r.segs, w) }));
}
