/**
 * What the user marks on the study calendar: agenda.md, in the study folder, next to the Tutor's notes.
 * Only this page writes it; the Tutor and the user (in the study folder) read it. Each day is a heading with a checklist:
 *
 *   ## 2026-12-24 · concluído
 *   - [x] passo 0.3 · a primeira fatia, de ponta a ponta
 *   - [x] revisão · o que foi cobrado
 *   - [ ] uma atividade do usuário
 */
export interface AgendaItem {
  text: string;
  done: boolean;
}
export interface AgendaDay {
  closed: boolean;
  items: AgendaItem[];
  /** Anything else written under the day: kept as it is. */
  other: string;
}
export interface Agenda {
  intro: string;
  days: Record<string, AgendaDay>;
}
export type Change =
  /** Puts an item on a day, or changes it there. `from`: the day it leaves. */
  | { do: "set"; date: string; text: string; done: boolean; from?: string }
  | { do: "remove"; date: string; text: string }
  | { do: "close"; date: string; closed: boolean };

export const MAX_TEXT = 1000;
const INTRO = "# Agenda\n\n> Gravada pela página **learning** do phx: o que foi feito em cada dia e as atividades do usuário.";

export const isDate = (s: unknown): s is string => typeof s === "string" && /^\d{4}-\d{2}-\d{2}$/.test(s) && !Number.isNaN(Date.parse(s));
export const stepText = (s: { id: string; text: string }) => `passo ${s.id} · ${s.text}`;
export const reviewText = (text: string) => `revisão · ${text}`;
/** The step or the review a line is about; neither = an activity of the user. */
export const stepOf = (text: string) => text.match(/^passo (\d+(?:\.\d+)?) · /)?.[1];
export const reviewOf = (text: string) => text.match(/^revisão · (.+)/)?.[1];

export function parseAgenda(text: string): Agenda {
  const [first = "", ...blocks] = text.replace(/\r\n/g, "\n").split(/^(?=## \d{4}-\d{2}-\d{2})/m);
  let intro = first;
  const days: Agenda["days"] = {};
  for (const block of blocks) {
    const [head = "", ...lines] = block.split("\n");
    const date = head.slice(3, 13);
    if (!isDate(date)) {
      intro += block;
      continue;
    }
    const day = (days[date] ??= { closed: false, items: [], other: "" });
    day.closed ||= /conclu[ií]do/i.test(head);
    const other: string[] = [];
    for (const line of lines) {
      const m = line.match(/^\s*[-*] \[([ xX])\] (.+)$/);
      if (m) day.items.push({ text: m[2]!.trim(), done: m[1] !== " " });
      else other.push(line);
    }
    day.other = [day.other, other.join("\n").trim()].filter(Boolean).join("\n");
  }
  return { intro: intro.trim(), days };
}

export function printAgenda({ intro, days }: Agenda): string {
  const blocks = Object.entries(days)
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([date, d]) => [`## ${date}${d.closed ? " · concluído" : ""}`, ...d.items.map((i) => `- [${i.done ? "x" : " "}] ${i.text}`), ...(d.other ? ["", d.other] : [])].join("\n"));
  return `${[intro || INTRO, ...blocks].join("\n\n")}\n`;
}

export function applyChange(agenda: Agenda, c: Change): Agenda {
  const days = structuredClone(agenda.days);
  const day = (date: string) => (days[date] ??= { closed: false, items: [], other: "" });
  const drop = (date: string, text: string) => {
    const d = days[date];
    if (d) d.items = d.items.filter((i) => i.text !== text);
  };
  if (c.do === "close") day(c.date).closed = c.closed;
  else if (c.do === "remove") drop(c.date, c.text);
  else {
    const step = stepOf(c.text);
    if (c.from && c.from !== c.date) drop(c.from, c.text);
    // a step is in one place only, even if the course note was reworded
    if (step) for (const [date, d] of Object.entries(days)) d.items = d.items.filter((i) => stepOf(i.text) !== step || (date === c.date && i.text === c.text));
    const here = day(c.date).items.find((i) => i.text === c.text);
    if (reviewOf(c.text) && !c.done) drop(c.date, c.text); // the queue is in revisao.md
    else if (here) here.done = c.done;
    else day(c.date).items.push({ text: c.text, done: c.done });
  }
  for (const [date, d] of Object.entries(days)) if (!d.closed && !d.items.length && !d.other) delete days[date];
  return { ...agenda, days };
}
