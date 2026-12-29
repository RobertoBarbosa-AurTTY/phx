import { expect, test } from "bun:test";
import { type Lesson, summarizeFocus } from "./focus";

const l = (data: string, resultado: Lesson["resultado"], minutos?: number): Lesson => ({ data, tema: "t", resultado, minutos });

test("streak counts days in a row and survives a day not studied yet", () => {
  const log = [l("2026-12-20", "dica"), l("2026-12-22", "sozinho", 30), l("2026-12-23", "solucao", 45)];
  expect(summarizeFocus(log, "2026-12-23").streak).toBe(2);
  expect(summarizeFocus(log, "2026-12-24").streak).toBe(2);
  expect(summarizeFocus(log, "2026-12-25").streak).toBe(0);
  expect(summarizeFocus(log, "2026-12-24")).toMatchObject({ minutes: 75, alone: 1, hinted: 1, solved: 1, last: { daysAgo: 1 } });
});

test("skipped lessons do not count, and an empty log is all zeros", () => {
  expect(summarizeFocus([l("2026-12-24", "pulou")], "2026-12-24")).toMatchObject({ streak: 0, alone: 0, hinted: 0, solved: 0, last: undefined });
  expect(summarizeFocus([], "2026-12-24")).toMatchObject({ streak: 0, minutes: 0 });
});

test("every day counts for the streak, weekends too", () => {
  const log = [l("2026-12-24", "sozinho"), l("2026-12-25", "sozinho")];
  expect(summarizeFocus(log, "2026-12-26").streak).toBe(2);
  expect(summarizeFocus(log, "2026-12-27").streak).toBe(0);
});
