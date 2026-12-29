import { describe, expect, test } from "bun:test";
import { sectionsOf, type BenchRow, type LearningData } from "../../lib/learning.js";
import { Canvas } from "../../text/canvas.js";
import { segsWidth } from "../../text/segments.js";
import { themeByName } from "../../theme.js";
import { learningOverlay, moveLearning } from "../input/learning.js";
import { detail, learningRows, nextStep } from "./learning.js";

const row = (over: Partial<BenchRow>): BenchRow => ({ at: "2026-12-08T12:00:00", set: 1, run: "r1", rep: 1, task: "t1", type: "code", model: "sonnet", ok: true, cost_usd: 0.02, ms: 100, ...over });
const empty: LearningData = { bench: [], events: [], evals: [], books: [], links: [] };
const book = (slug: string, pages: number) => ({ slug, title: `${slug}: a guide`, pages, sections: sectionsOf(pages) });
const full: LearningData = {
  ...empty,
  bench: [row({ ok: false }), row({ task: "t2" }), row({ at: "2026-12-15T12:00:00" }), row({ at: "2026-12-15T12:00:00", model: "ollama:x", cost_usd: 0 })],
  events: [{ at: "2026-12-14T08:00:00", text: "new prompt" }],
  books: [book("big", 600), book("small", 60), book("leaflet", 3)],
  links: [[0, 3, 1, 2]],
  evals: [{ at: "x", k: 5, recall: 0.5, questions: [{ book: "big", pages: [1], ok: true }, { book: "small", pages: [13], ok: false }, { book: "small", pages: [55], ok: false }] }],
};
const ctx = (chatW: number, chatH: number): any => ({ t: themeByName("onyx"), chatW, chatOuterW: chatW + 4, chatH, spinner: "·" });
const text = (rows: ReturnType<typeof learningRows>) => rows.map((r) => r.segs.map((s) => s.text).join(""));

describe("learning panel", () => {
  for (const [name, data] of [["empty", empty], ["full", full]] as const) {
    test(`${name}: fills the pane exactly, at any size and in every panel`, () => {
      for (const [w, h] of [[204, 50], [120, 34], [119, 40], [76, 20]] as const) {
        for (const panel of ["curve", "models", "map"] as const) {
          const rows = learningRows({ ...learningOverlay(data), panel }, ctx(w, h));
          expect(rows).toHaveLength(h);
          for (const r of rows) expect(segsWidth(r.segs)).toBeLessThanOrEqual(w);
          expect(text(rows).join("\n")).not.toMatch(/NaN|Infinity|undefined/);
        }
      }
    });
  }

  test("a big terminal shows the three panels, a small one only the focused one", () => {
    const big = text(learningRows(learningOverlay(full), ctx(204, 50))).join("\n");
    for (const t of ["CURVA DE APRENDIZADO", "QUEM RESOLVE O QUÊ", "MAPA DE CONHECIMENTO", "new prompt", "◆ recomendado", "big · 100%"]) expect(big).toContain(t);
    const small = text(learningRows(learningOverlay(full), ctx(76, 20))).join("\n");
    expect(small).toContain("CURVA DE APRENDIZADO");
    expect(small).not.toContain("MAPA DE CONHECIMENTO");
  });

  test("opens on the last week and the worst book; keys move the selection and stop at the edges", () => {
    let o = learningOverlay(full);
    expect(detail(o)).toContain("semana de 14/12: 100%");
    o = moveLearning(o, "", { leftArrow: true })!;
    o = moveLearning(o, "", { leftArrow: true })!;
    expect(detail(o)).toContain("semana de 07/12: 50%");
    o = moveLearning(o, "3", {})!;
    expect(o).toMatchObject({ panel: "map", book: 1, dot: 0 });
    o = moveLearning(o, "n", {})!;
    expect(detail(o)).toContain("small, páginas 13 a 18: a busca NÃO acha");
    o = moveLearning(moveLearning(o, "n", {})!, "n", {})!;
    expect(o).toMatchObject({ book: 1, dot: 2 });
    expect(moveLearning(o, "", { tab: true })!.panel).toBe("curve");
    expect(moveLearning(o, "z", {})).toBeUndefined();
  });

  test("the next step is the weakest point, or the first measurement", () => {
    expect(nextStep(learningOverlay(empty).summary)).toContain("primeira medição");
    expect(nextStep(learningOverlay(full).summary)).toContain("small está em 0%");
  });
});

test("canvas: dots share a cell, the higher rank keeps the colour and text covers both", () => {
  const c = new Canvas(3, 1);
  c.dot(0, 0, "#aaaaaa", 2);
  c.dot(1, 3, "#bbbbbb", 1);
  c.dot(99, 99, "#bbbbbb", 1);
  c.text(2, 0, "xyz", { fg: "#cccccc" });
  expect(c.toRows()[0]!.segs.map((s) => [s.text, s.fg])).toEqual([["⢁", "#aaaaaa"], [" ", undefined], ["x", "#cccccc"]]);
});
