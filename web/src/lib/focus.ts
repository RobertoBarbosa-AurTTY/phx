/** The study log of the "memoria" teacher (professor/progresso.jsonl), one line per exercise. */
export interface Lesson {
  data: string; // YYYY-MM-DD, in UTC
  tema: string;
  resultado: "sozinho" | "dica" | "solucao" | "pulou";
  minutos?: number; // only lessons timed by the MCP have it
}

export interface Focus {
  streak: number;
  minutes: number;
  last?: { tema: string; data: string; daysAgo: number };
  alone: number;
  hinted: number;
  solved: number;
}

const DAY = 86_400_000;

/** `studied`: days the Tutor's notes record; they count for the streak and the last class. */
export function summarizeFocus(lessons: Lesson[], today: string, studied: { data: string; tema: string }[] = []): Focus {
  const done = lessons.filter((l) => l.resultado !== "pulou");
  // the log is dated in UTC: at night its "tomorrow" is still today here
  const all = [...studied, ...done].map(({ data, tema }) => ({ data: data > today ? today : data, tema })).sort((a, b) => a.data.localeCompare(b.data));
  const days = new Set(all.map((l) => l.data));
  const before = (n: number) => new Date(Date.parse(today) - n * DAY).toISOString().slice(0, 10);
  // a day still not studied does not break the streak
  let at = days.has(today) ? 0 : 1;
  let streak = 0;
  while (days.has(before(at++))) streak++;
  const last = all.at(-1);
  const count = (r: Lesson["resultado"]) => done.filter((l) => l.resultado === r).length;
  return {
    streak,
    minutes: lessons.reduce((sum, l) => sum + (l.minutos ?? 0), 0),
    last: last && { tema: last.tema, data: last.data, daysAgo: Math.round((Date.parse(today) - Date.parse(last.data)) / DAY) },
    alone: count("sozinho"),
    hinted: count("dica"),
    solved: count("solucao"),
  };
}
