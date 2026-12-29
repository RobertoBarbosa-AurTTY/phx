import { expect, test } from "bun:test";
import { type Agenda, applyChange, type Change, parseAgenda, printAgenda, reviewText } from "./agenda";
import { buildSchedule, type Notes, parsePlan, studyLog } from "./schedule";

const notes: Notes = {
  course: "## Mapa\n\n## 0 · Arquitetura\nAula pronta.\n## 1 · Config\n- **Construir:** 1.1 `loadConfig` com zod 4.6. 1.2 erros claros.\n## 2 · Tela (opcional)\n- **Construir:** a tela.",
  classes: "## Passo 0.1: a decisão · ~25 min\n## Passo 0.3: o código · ~40 min",
  progress: "**Parei em:** módulo 0, passo 0.3 (em andamento, 2026-12-22).\n## Passos concluídos\n| Data | Passo |\n|---|---|",
  reviews: "| Próxima | Intervalo | Tipo | Módulo | O que cobrar |\n|---|---|---|---|---|\n| 2026-12-23 | 1 | consertar | 2 | o `this` |",
  errors: "- 2026-12-20 · classes · errou",
  agenda: "",
};
const THU = "2026-12-24";
const FRI = "2026-12-25";
const plan = parsePlan(notes);
/** The calendar after these changes, through the file and back. */
const after = (changes: Change[], today = THU) => {
  const agenda = changes.reduce<Agenda>((a, c) => parseAgenda(printAgenda(applyChange(a, c))), plan.agenda);
  return { ...buildSchedule({ ...plan, agenda }, today), log: studyLog({ ...plan, agenda }, today) };
};
const on = (s: { days: ReturnType<typeof after>["days"] }, date: string) => (s.days[date]?.items ?? []).map((i) => `${i.done ? "x" : " "} ${i.step?.id ?? i.title}`);
const step = (id: string, done = true, date = THU): Change => ({ do: "set", date, text: `passo ${id} · x`, done });

test("one step every day, weekends too, overdue review today", () => {
  const s = after([]);
  expect(on(s, THU)).toEqual(["  o this", "  0.3"]);
  expect(s.days[THU]!.items[1]).toMatchObject({ title: "o código", step: { min: 40 } });
  expect([on(s, FRI), on(s, "2026-12-26"), on(s, "2026-12-27"), on(s, "2026-12-28")]).toEqual([["  1.1"], ["  1.2"], ["  2"], []]);
  expect(s.days["2026-12-22"]?.studied).toEqual(["passo 0.3"]);
  expect(s.module).toEqual({ name: "Módulo 0 · Arquitetura", done: 1, total: 2 });
  expect(s.end).toBe("2026-12-27");
  expect(on(after([], "2026-12-28"), "2026-12-28")).toEqual(["  o this", "  0.3"]);
});

test("a step done stays on its day, and the next one can be brought forward", () => {
  const s = after([step("0.3")]);
  expect(on(s, THU)).toEqual(["  o this", "x 0.3"]);
  expect(on(s, FRI)).toEqual(["  1.1"]);
  expect(s.ahead?.id).toBe("1.1");
  expect(on(after([step("0.3"), step("1.1", false)]), THU)).toEqual(["  o this", "x 0.3", "  1.1"]);
  expect(on(after([step("0.3"), step("0.3", false)]), THU)).toEqual(["  o this", "  0.3"]);
});

test("closing the day moves what is left forward; opening it again brings it back", () => {
  const own: Change = { do: "set", date: THU, text: "ler DDIA", done: false };
  const s = after([own, { do: "close", date: THU, closed: true }]);
  expect(on(s, THU)).toEqual([]);
  expect(on(s, FRI)).toEqual(["  o this", "  0.3", "  ler DDIA"]);
  expect(on(after([own, { do: "close", date: THU, closed: true }, { do: "close", date: THU, closed: false }]), THU)).toEqual(["  o this", "  0.3", "  ler DDIA"]);
});

test("an activity not done follows to today, and is done on the day it was checked", () => {
  const own: Change = { do: "set", date: THU, text: "ler DDIA", done: false };
  expect(on(after([own], "2026-12-28"), "2026-12-28")).toContain("  ler DDIA");
  const s = after([own, { do: "set", date: "2026-12-28", from: THU, text: "ler DDIA", done: true }], "2026-12-28");
  expect(on(s, "2026-12-28")).toContain("x ler DDIA");
  expect(on(s, THU)).toEqual([]);
});

test("a review done leaves the queue until the Tutor sets a new date", () => {
  const done: Change = { do: "set", date: THU, text: reviewText("o this"), done: true };
  expect(on(after([done]), THU)).toEqual(["x o this", "  0.3"]);
  const agenda = applyChange(plan.agenda, done);
  const later = buildSchedule({ ...plan, agenda, reviews: [{ due: "2026-12-26", text: "o this" }] }, THU);
  expect(on(later, "2026-12-26")).toEqual(["  o this", "  1.2"]);
  expect(on(after([done, { ...done, done: false }]), THU)).toEqual(["  o this", "  0.3"]);
});

test("the days marked count as studied", () => {
  expect(after([]).log.map((l) => l.data)).toEqual(["2026-12-20", "2026-12-22"]);
  expect(after([step("0.3")]).log.at(-1)).toEqual({ data: THU, tema: "passo 0.3" });
  expect(after([{ do: "close", date: "2026-12-23", closed: true }]).log.at(-1)).toEqual({ data: "2026-12-23", tema: "dia concluído" });
});

test("what the user wrote by hand in agenda.md is kept", () => {
  const text = "# Minha agenda\n\ntexto livre\n\n## 2026-12-24 · concluído\n- [x] passo 0.3 · o código\n- [ ] ler\n\numa nota\n\n## 2026-12-25\n- [ ] outra\n";
  expect(printAgenda(parseAgenda(text))).toBe(text);
  expect(printAgenda(applyChange(parseAgenda(text), { do: "remove", date: THU, text: "ler" }))).toContain("uma nota");
});

test("the reading of a step comes with its book, page and what to look for", () => {
  const course = "## 1 · Config\n- **Construir:** 1.1 ler o 9.4. 1.2 outra.\n- **Leitura** (antes de construir):\n  - 1.1 [Livro A, p. 5–9](library:Livro-A#p5) + [Livro B, p. 7–8](library:b#p7): `unknown` × `any`: a diferença\n- **Compare:** x";
  const [a, b] = parsePlan({ ...notes, course }).steps;
  expect(a).toMatchObject({ text: "ler o 9.4.", focus: "unknown × any: a diferença", readings: [{ label: "Livro A, p. 5–9", slug: "Livro-A", page: 5 }, { label: "Livro B, p. 7–8", slug: "b", page: 7 }] });
  expect(b).toMatchObject({ readings: [] });
});

test("each milestone ends a stage, and its day carries it", () => {
  const course = "## 0 · A\n- **Construir:** 0.3 x. 0.4 y.\n- **MARCO 1:** um chat. Gravar uma demo.\n## 1 · B\n- **Construir:** 1.1 z.\n- **MARCO 2:** um agente, com custo.";
  const s = buildSchedule(parsePlan({ ...notes, course }), THU);
  expect(s.stages).toEqual([
    { name: "um chat", done: 0, total: 2, date: FRI },
    { name: "um agente", done: 0, total: 1, date: "2026-12-26" },
  ]);
  expect([s.stage, s.days[THU]?.milestone, s.days[FRI]?.milestone, s.days["2026-12-26"]?.milestone]).toEqual([0, undefined, 0, 1]);
});

test("empty notes give an empty calendar", () => {
  const s = buildSchedule(parsePlan({ course: "", classes: "", progress: "", reviews: "", errors: "", agenda: "" }), THU);
  expect(s.days).toEqual({});
  expect(s.module.total).toBe(0);
});
