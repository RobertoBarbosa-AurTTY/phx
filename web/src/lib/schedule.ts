/**
 * The study calendar, derived from the Tutor's notes and from what the user marked (agenda.ts). The plan
 * itself is never stored: a day not studied moves the steps forward on the next visit. Dates are YYYY-MM-DD.
 */
import { type Agenda, isDate, parseAgenda, reviewOf, reviewText, stepOf, stepText } from "./agenda";

export interface Reading {
  /** "Programming TypeScript, p. 129–138" */
  label: string;
  slug: string;
  page: number;
}
export interface Step {
  id: string;
  module: string;
  text: string;
  min?: number;
  /** Pages of the library to read before building, and what to look for in them. */
  readings: Reading[];
  focus?: string;
  /** Position in Plan.stages. */
  stage: number;
}
export interface Review {
  due: string;
  text: string;
}
export interface Studied {
  data: string;
  tema: string;
}
export interface Notes {
  course: string;
  progress: string;
  reviews: string;
  errors: string;
  /** The ready-made classes (aulas/): where a module without "Construir" lists its steps. */
  classes: string;
  agenda: string;
}
/** The notes, read. */
export interface Plan {
  steps: Step[];
  /** The stretches of the course, each ending in a milestone ("**MARCO 1:** ..."): their names. */
  stages: string[];
  /** The first step not done yet, by progresso.md. */
  at: number;
  reviews: Review[];
  studied: Studied[];
  agenda: Agenda;
}
export interface Item {
  kind: "step" | "review" | "own";
  /** Its line in agenda.md. */
  text: string;
  title: string;
  done: boolean;
  /** The day agenda.md has it on, when it is there. */
  from?: string;
  step?: Step;
  late?: boolean;
}
export interface Day {
  /** What the Tutor's notes say was studied. */
  studied: string[];
  items: Item[];
  closed: boolean;
  /** The stage whose last step falls here. */
  milestone?: number;
}
export interface Schedule {
  today: string;
  days: Record<string, Day>;
  module: { name: string; done: number; total: number };
  /** `date`: when its last step falls; undefined = already behind. */
  stages: { name: string; done: number; total: number; date?: string }[];
  /** The stage being studied. */
  stage: number;
  /** The next step, when it is not on today's list: it can be brought forward. */
  ahead?: Step;
  /** When the last step falls. */
  end?: string;
}

const MAX_REVIEWS = 3; // rule of revisao.md
const plain = (s: string) => s.replace(/\*\*|`|\[\[|\]\]/g, "").trim();
const cells = (line: string) => line.split("|").slice(1, -1).map((c) => c.trim());

/** "  - 9.1 [Book, p. 1–5](library:slug#p1) + [...](...): what to look for", by step. */
function parseReadings(block: string) {
  return new Map(
    [...block.matchAll(/^ +- (\d+\.\d+) (\[.+)$/gm)].map(([, id, line]) => {
      const readings = [...line!.matchAll(/\[([^\]]+)\]\(library:([^)#\s]+)#p(\d+)\)/g)].map((m) => ({ label: m[1]!, slug: m[2]!, page: Number(m[3]) }));
      return [id!, { readings, focus: plain(line!.match(/.*\): (.+)$/)?.[1] ?? "") || undefined }];
    }),
  );
}

export function parseSteps(course: string, classes: string): Step[] {
  let milestones = 0;
  const minutes = new Map([...classes.matchAll(/^## Passo (\d+\.\d+):.*~(\d+) min/gm)].map((m) => [m[1]!, Number(m[2])]));
  return course.split(/^## (?=\d+ · )/m).slice(1).flatMap((block) => {
    const [, n, title] = block.match(/^(\d+) · (.+)/)!;
    const stage = milestones;
    if (/\*\*MARCO \d+:\*\*/.test(block)) milestones++;
    const module = `Módulo ${n} · ${plain(title!)}`;
    const reading = parseReadings(block);
    const step = (id: string, text: string): Step => ({ id, module, text: plain(text), min: minutes.get(id), stage, readings: [], ...reading.get(id) });
    const build = block.match(/\*\*Construir[^*]*\*\*(.+)/)?.[1] ?? "";
    let steps = build.split(new RegExp(`(?=(?<![\\w.])${n}\\.\\d+ )`)).flatMap((part) => {
      const m = part.match(new RegExp(`^(${n}\\.\\d+) (.+)`));
      return m ? [step(m[1]!, m[2]!)] : [];
    });
    if (!steps.length) steps = [...classes.matchAll(new RegExp(`^## Passo (${n}\\.\\d+): (.+)`, "gm"))].map((m) => step(m[1]!, m[2]!.split(" · ")[0]!));
    return steps.length ? steps : [step(n!, title!)];
  });
}

/** "**Parei em:** módulo 0, passo 0.3 (em andamento, 2026-12-22)." */
function stoppedAt(progress: string) {
  const line = progress.match(/\*\*Parei em:\*\*(.+)/)?.[1] ?? "";
  return { step: line.match(/passo (\d+\.\d+)/)?.[1], ongoing: line.includes("em andamento"), data: line.match(/\d{4}-\d{2}-\d{2}/)?.[0] };
}

function studiedDays({ progress, errors }: Pick<Notes, "progress" | "errors">): Studied[] {
  const at = stoppedAt(progress);
  const done = (progress.split(/^## Passos concluídos/m)[1] ?? "").split("\n").map(cells);
  return [
    ...done.map((c) => ({ data: c[0] ?? "", tema: `passo ${plain(c[1] ?? "")}` })),
    ...[...errors.matchAll(/^- (\d{4}-\d{2}-\d{2}) · ([^·\n]+)/gm)].map((m) => ({ data: m[1]!, tema: plain(m[2]!) })),
    ...(at.data && at.step ? [{ data: at.data, tema: `passo ${at.step}` }] : []),
  ]
    .filter((s, i, all) => isDate(s.data) && all.findIndex((x) => x.data === s.data && x.tema === s.tema) === i)
    .sort((a, b) => a.data.localeCompare(b.data));
}

export function parsePlan(notes: Notes): Plan {
  const steps = parseSteps(notes.course, notes.classes);
  const milestones = [...notes.course.matchAll(/\*\*MARCO \d+:\*\* ([^.,\n]+)/g)].map((m) => plain(m[1]!));
  const at = stoppedAt(notes.progress);
  const found = steps.findIndex((s) => s.id === at.step);
  return {
    steps,
    stages: Array.from({ length: (steps.at(-1)?.stage ?? -1) + 1 }, (_, i) => milestones[i] ?? "fim da trilha"),
    at: found < 0 ? 0 : found + (at.ongoing ? 0 : 1),
    reviews: notes.reviews.split("\n").map(cells).filter((c) => isDate(c[0]) && c[4]).map((c) => ({ due: c[0]!, text: plain(c[4]!) })).sort((a, b) => a.due.localeCompare(b.due)),
    studied: studiedDays(notes),
    agenda: parseAgenda(notes.agenda),
  };
}

export const addDays = (date: string, n: number) => new Date(Date.parse(date) + n * 86_400_000).toISOString().slice(0, 10);
/** 0 = Monday. */
export const weekday = (date: string) => (new Date(date).getUTCDay() + 6) % 7;
/** Every day is a study day. */
export const nextDay = (date: string) => addDays(date, 1);
/** The date on this computer's clock, not in UTC. */
export const localDate = (d = new Date()) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

/** One step per day from today on, weekends too; what was not done on a past day, or on a closed one, moves forward. */
export function buildSchedule({ steps, stages, at, reviews, studied, agenda }: Plan, today: string): Schedule {
  const days: Record<string, Day> = {};
  const day = (date: string) => (days[date] ??= { studied: [], items: [], closed: false });
  const byId = new Map(steps.map((s) => [s.id, s]));
  const closedToday = agenda.days[today]?.closed ?? false;
  /** The first day from `date` on that can still receive something. */
  const open = (date: string) => (date > today ? date : closedToday ? nextDay(today) : today);

  for (const s of studied) day(s.data).studied.push(s.tema);
  const doneSteps = new Set<string>();
  const reviewed: Review[] = [];
  let pulled = false;
  for (const [date, d] of Object.entries(agenda.days).sort(([a], [b]) => a.localeCompare(b))) {
    if (d.closed) day(date).closed = true;
    for (const { text, done } of d.items) {
      const id = stepOf(text);
      const step = id ? byId.get(id) : undefined;
      const review = reviewOf(text);
      if (step) {
        if (done) {
          doneSteps.add(step.id);
          day(date).items.push({ kind: "step", text: stepText(step), title: step.text, done, from: date, step });
        } else if (date === today) pulled = true;
      } else if (review) {
        if (!done) continue;
        reviewed.push({ due: date, text: review });
        day(date).items.push({ kind: "review", text, title: review, done, from: date });
      } else day(done ? date : open(date)).items.push({ kind: "own", text, title: text, done, from: date });
    }
  }

  const left = steps.slice(at).filter((s) => !doneSteps.has(s.id));
  const didStep = days[today]?.items.some((i) => i.kind === "step") ?? false;
  let date = closedToday || (!pulled && didStep) ? nextDay(today) : today;
  const ahead = date === today ? undefined : left[0];
  let end: string | undefined;
  const ends = new Map<number, string>();
  for (const step of left) {
    ends.set(step.stage, date);
    day(date).items.push({ kind: "step", text: stepText(step), title: step.text, done: false, step });
    end = date;
    date = nextDay(date);
  }

  for (const r of reviews) {
    // done since it was due: the Tutor has not moved it in revisao.md yet
    if (reviewed.some((d) => d.text === r.text && d.due >= r.due)) continue;
    let on = open(r.due);
    while (day(on).items.filter((i) => i.kind === "review" && !i.done).length >= MAX_REVIEWS) on = nextDay(on);
    day(on).items.push({ kind: "review", text: reviewText(r.text), title: r.text, done: false, late: r.due < today });
  }
  for (const [stage, date] of ends) day(date).milestone = stage;
  const order = { review: 0, step: 1, own: 2 };
  for (const d of Object.values(days)) d.items.sort((a, b) => order[a.kind] - order[b.kind]);

  const name = (left[0] ?? steps.at(-1))?.module ?? "";
  const tally = (list: Step[]) => ({ done: list.filter((s) => steps.indexOf(s) < at || doneSteps.has(s.id)).length, total: list.length });
  return {
    today,
    days,
    module: { name, ...tally(steps.filter((s) => s.module === name)) },
    stages: stages.map((name, i) => ({ name, ...tally(steps.filter((s) => s.stage === i)), date: ends.get(i) })),
    stage: (left[0] ?? steps.at(-1))?.stage ?? 0,
    ahead,
    end,
  };
}

/** Was there study on this day? Today only counts as such on the calendar once it is closed. */
export const isStudied = (d: Day | undefined, past: boolean) => !!d && (d.closed || d.studied.length > 0 || (past && d.items.some((i) => i.done)));

/** Every day studied, by the notes and by the agenda: the streak and the last class. */
export function studyLog({ studied, agenda }: Plan, today: string): Studied[] {
  const marked = Object.entries(agenda.days).flatMap(([data, d]) => {
    const last = d.items.filter((i) => i.done).at(-1)?.text;
    if (data > today || (!d.closed && !last)) return [];
    const id = last && stepOf(last);
    return [{ data, tema: id ? `passo ${id}` : last ? (reviewOf(last) ? "revisão" : last) : "dia concluído" }];
  });
  return [...studied, ...marked].sort((a, b) => a.data.localeCompare(b.data));
}
