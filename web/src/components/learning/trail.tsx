import type { Schedule } from "@/lib/schedule";
import { Icon } from "../icons";
import { shortDay, STAGE_COLOR } from "./calendar";

/** The whole course in one line: its stages, each ending in a milestone. A click takes the calendar there. */
export function Trail({ schedule, onGo }: { schedule: Schedule; onGo: (date: string) => void }) {
  const { stages, stage: current, module, today, end } = schedule;
  const goal = stages[current]?.date;
  const away = goal ? Math.round((Date.parse(goal) - Date.parse(today)) / 86_400_000) : undefined;
  const done = stages.reduce((n, s) => n + s.done, 0);
  const total = stages.reduce((n, s) => n + s.total, 0);
  return (
    <section aria-labelledby="trail" className="min-w-0 rounded-box border border-line bg-panel p-4">
      <div className="flex flex-wrap items-baseline gap-x-4">
        <h2 id="trail" className="text-base font-bold text-white">Trilha</h2>
        <p className="flex-1 text-xs text-dim">{module.name}: {module.done} de {module.total}{away !== undefined && ` · marco ${current + 1} ${away ? `em ${away} ${away === 1 ? "dia" : "dias"}` : "é hoje"}`}</p>
        <p className="text-xs text-dim"><b className="text-white">{done} de {total}</b> passos{end && ` · termina em ${shortDay(end)}/${end.slice(0, 4)}`}</p>
      </div>
      <ol className="mt-3 grid grid-cols-2 gap-x-1.5 gap-y-3 sm:grid-cols-4 lg:grid-cols-7">
        {stages.map((s, i) => {
          const over = s.done === s.total;
          return (
            <li key={i} aria-current={i === current ? "step" : undefined} className="min-w-0">
              <button disabled={!s.date} onClick={() => s.date && onGo(s.date)} title={`Marco ${i + 1}: ${s.name}`} className={`flex h-full w-full flex-col rounded-box pb-1.5 text-left text-xs enabled:hover:bg-selected ${i === current ? "bg-raised" : ""}`}>
                <span aria-hidden className="block h-1.5 w-full shrink-0 overflow-hidden rounded-full" style={{ background: `color-mix(in srgb, ${STAGE_COLOR[i]} 30%, transparent)` }}>
                  <span className="block h-full transition-[width] duration-300" style={{ width: `${(100 * s.done) / s.total}%`, background: over ? "var(--color-green)" : STAGE_COLOR[i] }} />
                </span>
                <span className="mt-2 flex items-center gap-1.5 px-2">
                  <span style={{ color: over ? "var(--color-green)" : STAGE_COLOR[i] }}><Icon name={over ? "done" : "flag"} className="size-4" /></span>
                  <b className="text-white">{over ? "feito" : s.date && shortDay(s.date)}</b>
                </span>
                <span className={`mt-1 px-2 ${i === current ? "text-text" : "text-dim"}`}>{s.name}</span>
              </button>
            </li>
          );
        })}
      </ol>
    </section>
  );
}
