/**
 * Learning panel (/learning): is phx getting better, and where?
 *
 * The models themselves never learn from use. What can improve is phx around them (books, prompts,
 * model choice), so the proof is the same fixed tasks measured again over time.
 *
 * Sources, all on this computer (~/.local/state/phoenix-a):
 * - bench.jsonl: one line per execution of a fixed task (src/bench/run.ts, `bun run bench`).
 * - learning-events.jsonl: /learning mark <text>, what changed and when.
 * - evals.jsonl (in the knowledge index folder): each `phx_knowledge.cli eval`, question by question.
 *
 * `summarizeLearning` is pure; ui/overlays/learning.ts draws its result.
 */
import { Database } from "bun:sqlite";
import { dirname, join } from "node:path";
import { knowledgeIndexPath } from "./knowledge.js";
import { localDay } from "./format.js";
import { readJsonl } from "./jsonl.js";
import { statePath } from "./paths.js";

export const benchFile = () => statePath("bench.jsonl");
export const eventsFile = () => statePath("learning-events.jsonl");
export const evalsFile = () => join(dirname(knowledgeIndexPath()), "evals.jsonl");

/** Accuracy from which a model is good enough for a kind of task. */
export const GOOD = 0.8;

export const TASK_TYPES = ["code", "summary", "extraction", "reasoning", "books"] as const;
export type TaskType = (typeof TASK_TYPES)[number];

export interface BenchRow {
  at: string;
  /** Version of the task set: results of different sets are never compared. */
  set: number;
  /** One `bun run bench`, and the repetition inside it. */
  run: string;
  rep: number;
  task: string;
  type: TaskType;
  model: string;
  ok: boolean;
  cost_usd: number;
  ms: number;
}
export interface LearningEvent {
  at: string;
  text: string;
}
export interface EvalRun {
  at: string;
  k: number;
  recall: number;
  questions: { book: string; pages: number[]; ok: boolean }[];
}
/** A stretch of a book: one dot of the map. */
export interface Section {
  from: number;
  to: number;
}
export interface MapBook {
  slug: string;
  title: string;
  pages: number;
  sections: Section[];
}
/** Two sections of different books about the same thing: [book, section, book, section]. */
export type MapLink = [number, number, number, number];

/** Monday of the week of `iso`, local time, as yyyy-mm-dd. */
export function weekOf(iso: string): string {
  const d = new Date(iso);
  d.setHours(12, 0, 0, 0);
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7));
  return localDay(d);
}

export type Level = "good" | "mid" | "bad" | "none";
export const levelOf = (rate: number | undefined): Level => (rate === undefined ? "none" : rate >= GOOD ? "good" : rate >= 0.5 ? "mid" : "bad");

export interface Week {
  week: string;
  accuracy: number;
  /** Lowest and highest repetition: how much the score moves by chance. */
  low: number;
  high: number;
  runs: number;
  /** undefined when nothing was right. */
  costPerRight: number | undefined;
  events: string[];
}
export interface Cell {
  rate: number;
  n: number;
  cost: number;
}
export interface LearningSummary {
  model: string | undefined;
  tasks: number;
  weeks: Week[];
  /** Tasks failed in the last two measured weeks; undefined before there are two. */
  repeated: string[] | undefined;
  models: string[];
  /** Latest week of each model, by kind of task. */
  cells: Record<string, Partial<Record<TaskType, Cell>>>;
  /** Cheapest model at GOOD or more, per kind of task. */
  best: Partial<Record<TaskType, string>>;
  books: (MapBook & { rate: number | undefined; levels: Level[] })[];
  links: MapLink[];
}

export interface LearningData {
  bench: BenchRow[];
  events: LearningEvent[];
  evals: EvalRun[];
  books: MapBook[];
  links: MapLink[];
}

const mean = (xs: number[]) => xs.reduce((a, b) => a + b, 0) / xs.length;
const rate = (rows: { ok: boolean }[]) => rows.filter((r) => r.ok).length / rows.length;
function groupBy<T>(rows: T[], key: (r: T) => string): Map<string, T[]> {
  const out = new Map<string, T[]>();
  for (const r of rows) {
    const k = key(r);
    const list = out.get(k);
    if (list) list.push(r);
    else out.set(k, [r]);
  }
  return out;
}
const byKey = <T>(m: Map<string, T>) => [...m].sort((a, b) => a[0].localeCompare(b[0]));

export function summarizeLearning(data: LearningData, wanted?: string): LearningSummary {
  const set = Math.max(0, ...data.bench.map((r) => r.set));
  const bench = data.bench.filter((r) => r.set === set);
  const perModel = groupBy(bench, (r) => r.model);
  // The curve follows one model, the most measured: mixing models would move it on its own.
  const measured = [...perModel].map(([m, rows]) => ({ m, weeks: groupBy(rows, (r) => weekOf(r.at)).size, n: rows.length }));
  measured.sort((a, b) => b.weeks - a.weeks || b.n - a.n || a.m.localeCompare(b.m));
  const model = wanted && perModel.has(wanted) ? wanted : measured[0]?.m;
  const rows = model ? perModel.get(model)! : [];

  const byWeek = byKey(groupBy(rows, (r) => weekOf(r.at)));
  const weeks: Week[] = byWeek.map(([week, list]) => {
    const reps = [...groupBy(list, (r) => `${r.run}/${r.rep}`).values()].map(rate);
    const right = list.filter((r) => r.ok).length;
    return {
      week,
      accuracy: rate(list),
      low: Math.min(...reps),
      high: Math.max(...reps),
      runs: reps.length,
      costPerRight: right ? list.reduce((n, r) => n + r.cost_usd, 0) / right : undefined,
      events: [],
    };
  });
  // A change shows on the first week measured from it on: that is where its effect can appear.
  for (const e of data.events) weeks.find((w) => w.week >= weekOf(e.at))?.events.push(e.text);

  const failed = (list: BenchRow[]) => new Set([...groupBy(list, (r) => r.task)].filter(([, l]) => rate(l) < 0.5).map(([t]) => t));
  let repeated: string[] | undefined;
  if (byWeek.length >= 2) {
    const before = failed(byWeek.at(-2)![1]);
    repeated = [...failed(byWeek.at(-1)![1])].filter((t) => before.has(t));
  }

  const cells: LearningSummary["cells"] = {};
  for (const [m, list] of perModel) {
    const last = byKey(groupBy(list, (r) => weekOf(r.at))).at(-1)![1];
    cells[m] = {};
    for (const [t, l] of groupBy(last, (r) => r.type)) cells[m]![t as TaskType] = { rate: rate(l), n: l.length, cost: mean(l.map((r) => r.cost_usd)) };
  }
  const best: LearningSummary["best"] = {};
  for (const t of TASK_TYPES) {
    const ok = Object.entries(cells).filter(([, c]) => (c[t]?.rate ?? 0) >= GOOD);
    ok.sort((a, b) => a[1][t]!.cost - b[1][t]!.cost || b[1][t]!.rate - a[1][t]!.rate);
    if (ok[0]) best[t] = ok[0][0];
  }

  const questions = data.evals.at(-1)?.questions ?? [];
  const books = data.books.map((b) => {
    const mine = questions.filter((q) => q.book === b.slug);
    return {
      ...b,
      rate: mine.length ? rate(mine) : undefined,
      levels: b.sections.map((s) => {
        const about = mine.filter((q) => q.pages.some((p) => p >= s.from && p <= s.to));
        return levelOf(about.length ? rate(about) : undefined);
      }),
    };
  });

  return {
    model,
    tasks: new Set(rows.map((r) => r.task)).size,
    weeks,
    repeated,
    models: measured.map((x) => x.m),
    cells,
    best,
    books,
    links: data.links,
  };
}

// ---- the map, from the library index

const MAX_DOTS = 84;
const LINKS_PER_PAIR = 6;
/** A leaflet of a few pages is about everything at once: it would be the closest to every book. */
const MIN_SECTIONS_TO_LINK = 5;

/** Splits a book into at most MAX_DOTS stretches of pages. */
export function sectionsOf(pages: number): Section[] {
  const n = Math.max(1, Math.min(MAX_DOTS, Math.ceil(pages / 6)));
  return Array.from({ length: n }, (_, i) => ({ from: Math.floor((i * pages) / n) + 1, to: Math.floor(((i + 1) * pages) / n) }));
}

/** Books, their sections, and the closest sections between books (mean embedding, cosine). The links take seconds: only the terminal's map draws them. */
export function readMap(path = knowledgeIndexPath(), withLinks = true): { books: MapBook[]; links: MapLink[] } {
  let db: Database;
  try {
    db = new Database(path, { readonly: true });
  } catch {
    return { books: [], links: [] };
  }
  try {
    const docs = db.query("SELECT id, slug, title, pages FROM docs ORDER BY pages DESC").all() as (MapBook & { id: number })[];
    const books = docs.map(({ slug, title, pages }) => ({ slug, title, pages, sections: sectionsOf(pages) }));
    if (!withLinks) return { books, links: [] };
    const vectors = docs.map((d, i) => {
      const sections = books[i]!.sections;
      const sums: (Float32Array | undefined)[] = sections.map(() => undefined);
      for (const c of db.query("SELECT page, vec FROM chunks WHERE doc_id = ? AND vec IS NOT NULL").iterate(d.id) as Iterable<{ page: number; vec: Uint8Array }>) {
        const at = sections.findIndex((s) => c.page <= s.to);
        if (at < 0) continue;
        const v = new Float16Array(c.vec.slice().buffer);
        const sum = (sums[at] ??= new Float32Array(v.length));
        for (let k = 0; k < v.length; k++) sum[k]! += v[k]!;
      }
      for (const s of sums) {
        if (!s) continue;
        const norm = Math.hypot(...s) || 1;
        for (let k = 0; k < s.length; k++) s[k]! /= norm;
      }
      return sums;
    });
    const links: MapLink[] = [];
    for (let a = 0; a < books.length; a++) {
      for (let b = a + 1; b < books.length; b++) {
        if (Math.min(books[a]!.sections.length, books[b]!.sections.length) < MIN_SECTIONS_TO_LINK) continue;
        const pairs: { score: number; link: MapLink }[] = [];
        vectors[a]!.forEach((va, i) => {
          if (!va) return;
          vectors[b]!.forEach((vb, j) => {
            if (!vb) return;
            let score = 0;
            for (let k = 0; k < va.length; k++) score += va[k]! * vb[k]!;
            pairs.push({ score, link: [a, i, b, j] });
          });
        });
        pairs.sort((x, y) => y.score - x.score);
        links.push(...pairs.slice(0, LINKS_PER_PAIR).map((p) => p.link));
      }
    }
    return { books, links };
  } catch {
    return { books: [], links: [] };
  } finally {
    db.close();
  }
}

export function readLearning(withLinks = true): LearningData {
  return {
    bench: readJsonl(benchFile()),
    events: readJsonl(eventsFile()),
    evals: readJsonl(evalsFile()),
    ...readMap(undefined, withLinks),
  };
}
