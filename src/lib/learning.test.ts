import { describe, expect, test } from "bun:test";
import { sectionsOf, summarizeLearning, weekOf, type BenchRow, type LearningData } from "./learning.js";

const row = (over: Partial<BenchRow>): BenchRow => ({
  at: "2026-12-08T12:00:00", set: 1, run: "r1", rep: 1, task: "t1", type: "code", model: "sonnet", ok: true, cost_usd: 0.02, ms: 100, ...over,
});
const data = (over: Partial<LearningData>): LearningData => ({ bench: [], events: [], evals: [], books: [], links: [], ...over });

describe("summarizeLearning", () => {
  test("weeks start on Monday", () => {
    expect(weekOf("2026-12-14T00:30:00")).toBe("2026-12-14");
    expect(weekOf("2026-12-20T23:30:00")).toBe("2026-12-14");
  });

  test("accuracy, chance band, cost per right answer and repeated failures", () => {
    const s = summarizeLearning(data({
      bench: [
        row({}), row({ rep: 2, ok: false }), row({ task: "t2", ok: false }), row({ task: "t2", rep: 2, ok: false }),
        row({ at: "2026-12-15T12:00:00", run: "r2" }), row({ at: "2026-12-15T12:00:00", run: "r2", task: "t2", ok: false }),
      ],
    }));
    expect(s.weeks.map((w) => [w.week, w.accuracy, w.low, w.high, w.runs])).toEqual([["2026-12-07", 0.25, 0, 0.5, 2], ["2026-12-14", 0.5, 0.5, 0.5, 1]]);
    expect(s.weeks[0]!.costPerRight).toBeCloseTo(0.08);
    expect(s.repeated).toEqual(["t2"]);
  });

  test("results of an older task set are left out", () => {
    const s = summarizeLearning(data({ bench: [row({ ok: false }), row({ set: 2, at: "2026-12-15T12:00:00" })] }));
    expect(s.weeks.map((w) => w.accuracy)).toEqual([1]);
    expect(s.repeated).toBeUndefined();
  });

  test("recommends the cheapest model among the good ones, never a cheap bad one", () => {
    const many = (model: string, right: number, cost_usd: number) => Array.from({ length: 10 }, (_, i) => row({ model, rep: i, ok: i < right, cost_usd }));
    const bench = [...many("sonnet", 10, 0.02), ...many("deepseek-flash", 8, 0.001), ...many("ollama:x", 5, 0)];
    expect(summarizeLearning(data({ bench })).best).toEqual({ code: "deepseek-flash" });
    expect(summarizeLearning(data({ bench: many("ollama:x", 5, 0) })).best).toEqual({});
  });

  test("a change lands on the first week measured after it", () => {
    const s = summarizeLearning(data({
      bench: [row({}), row({ at: "2026-12-15T12:00:00" })],
      events: [{ at: "2026-12-14T08:00:00", text: "new book" }],
    }));
    expect(s.weeks.map((w) => w.events)).toEqual([[], ["new book"]]);
  });

  test("a book is coloured by the last eval, only where a question reaches", () => {
    const sections = [{ from: 1, to: 6 }, { from: 7, to: 12 }, { from: 13, to: 18 }];
    const s = summarizeLearning(data({
      books: [{ slug: "a", title: "A", pages: 18, sections }, { slug: "b", title: "B", pages: 18, sections }],
      evals: [{ at: "x", k: 5, recall: 0, questions: [{ book: "a", pages: [1], ok: false }] }, { at: "y", k: 5, recall: 0.5, questions: [{ book: "a", pages: [2], ok: true }, { book: "a", pages: [8], ok: false }] }],
    }));
    expect(s.books[0]).toMatchObject({ rate: 0.5, levels: ["good", "bad", "none"] });
    expect(s.books[1]).toMatchObject({ rate: undefined, levels: ["none", "none", "none"] });
  });

  test("sections cover every page once", () => {
    for (const pages of [1, 3, 199, 1245]) {
      const s = sectionsOf(pages);
      expect(s[0]!.from).toBe(1);
      expect(s.at(-1)!.to).toBe(pages);
      s.slice(1).forEach((x, i) => expect(x.from).toBe(s[i]!.to + 1));
    }
  });
});
