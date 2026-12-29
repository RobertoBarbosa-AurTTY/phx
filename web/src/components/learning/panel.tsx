"use client";

import { startTransition, useMemo, useOptimistic, useState } from "react";
import { changeAgenda } from "@/app/actions";
import { applyChange, type Change } from "@/lib/agenda";
import type { Focus } from "@/lib/focus";
import { buildSchedule, type Plan } from "@/lib/schedule";
import { Calendar, DayPopup, longDay, pageOf } from "./calendar";
import { Maps } from "./maps";
import { Now } from "./now";
import { Trail } from "./trail";

/** The place to study: what to do now, the days ahead, the whole course and what the books hold. */
export function LearningPanel({ focus, plan, today }: { focus: Focus; plan: Plan; today: string }) {
  // marked at once; the file is written behind, and the page read again from it
  const [agenda, mark] = useOptimistic(plan.agenda, applyChange);
  const schedule = useMemo(() => buildSchedule({ ...plan, agenda }, today), [plan, agenda, today]);
  const [picked, setPicked] = useState<string>();
  const [page, setPage] = useState(0);
  const [error, setError] = useState<string>();

  const change = (c: Change) =>
    startTransition(async () => {
      mark(c);
      const wrong = await changeAgenda(c).catch(() => "Não consegui salvar: o phx-web não respondeu.");
      startTransition(() => setError(wrong));
    });

  const [date, next] = Object.entries(schedule.days)
    .filter(([d]) => d > today)
    .sort(([a], [b]) => a.localeCompare(b))
    .flatMap(([d, day]) => day.items.filter((i) => i.kind === "step").map((i) => [d, i] as const))[0] ?? [];

  return (
    <>
      <main className="min-h-0 flex-1 overflow-y-auto p-4">
        <h1 className="sr-only">Estudo</h1>
        <div className="grid min-h-full gap-4 xl:h-full xl:min-h-[46rem] xl:grid-cols-[minmax(0,1.24fr)_minmax(0,1fr)] xl:grid-rows-[auto_minmax(0,1fr)_auto]">
          <Now schedule={schedule} focus={focus} error={picked ? undefined : error} onChange={change} onOpen={() => setPicked(today)} />
          <Calendar schedule={schedule} page={page} onPage={setPage} onPick={setPicked} />
          <Maps />
          <Trail schedule={schedule} onGo={(d) => setPage(pageOf(d, today))} />
        </div>
      </main>
      {date && next && (
        <footer className="flex min-h-10 shrink-0 items-center gap-3 border-t border-line bg-raised px-4 py-2">
          <span className="shrink-0 font-bold text-white">Depois</span>
          <span className="min-w-0 truncate"><span className="text-dim">{longDay(date)} · passo {next.step!.id} ·</span> {next.title}</span>
        </footer>
      )}
      {picked && <DayPopup key={picked} date={picked} schedule={schedule} error={error} onChange={change} onClose={() => setPicked(undefined)} />}
    </>
  );
}
