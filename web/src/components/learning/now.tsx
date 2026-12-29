import { useRouter } from "next/navigation";
import type { ReactNode } from "react";
import { type Change, stepText } from "@/lib/agenda";
import type { Focus } from "@/lib/focus";
import { nextDay, type Schedule, type Step } from "@/lib/schedule";
import { DRAFT } from "@/lib/draft";
import { Icon } from "../icons";
import { Check, count, EMPTY, longDay, MAIN, Readings } from "./calendar";

const GHOST = "shrink-0 rounded-box border border-line px-3 py-1.5 hover:bg-selected";
const hours = (minutes: number) => (minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)}h${String(minutes % 60).padStart(2, "0")}`);
const days = (n: number) => `${n} ${n === 1 ? "dia" : "dias"}`;

/** What the chat gets, waiting in its box: the user picks the tab and sends it. */
const lesson = (s: Step) => [`Aula: passo ${s.id} do phx-zero (${s.module}): ${s.text}`, s.readings.length > 0 && `Leitura de hoje: ${s.readings.map((r) => r.label).join("; ")}.${s.focus ? ` O que procurar: ${s.focus}.` : ""}`].filter(Boolean).join("\n");

/** What to study now, in order: review, read, build. */
export function Now({ schedule, focus, error, onChange, onOpen }: { schedule: Schedule; focus: Focus; error?: string; onChange: (c: Change) => void; onOpen: () => void }) {
  const router = useRouter();
  const { today, ahead } = schedule;
  const { items, closed } = schedule.days[today] ?? EMPTY;
  const waiting = items.filter((i) => !i.done);
  const reviews = items.filter((i) => i.kind === "review");
  const review = reviews.find((i) => !i.done) ?? reviews.at(-1);
  const steps = items.filter((i) => i.kind === "step");
  const build = steps.find((i) => !i.done) ?? steps.at(-1);
  const own = waiting.filter((i) => i.kind === "own").length;
  const tomorrow = schedule.days[nextDay(today)]?.items.find((i) => i.kind === "step");
  const toggle = (i: (typeof items)[number]) => onChange({ do: "set", date: today, text: i.text, done: !i.done, from: i.from });
  const facts = [
    `sequência: ${days(focus.streak)}`,
    focus.last && `última aula: ${focus.last.daysAgo ? `há ${days(focus.last.daysAgo)}` : "hoje"}`,
    focus.minutes > 0 && `${hours(focus.minutes)} de aula`,
  ].filter(Boolean);

  return (
    <section aria-labelledby="now" className="rounded-box border border-line bg-panel p-4 xl:col-span-2">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <h2 id="now" className="text-lg font-bold text-white">
          <span className={closed ? "text-green" : "text-accent"}>{closed ? "Concluído" : "Agora"}</span> · {longDay(today)}
        </h2>
        <p className="flex-1 text-xs text-dim">{facts.join(" · ")}</p>
        <button className={GHOST} onClick={onOpen}>
          Ver o dia · {count(items)}{own > 0 && ` (${own} ${own === 1 ? "sua" : "suas"})`}
        </button>
        {!closed && !waiting.length && ahead && (
          <button className={GHOST} onClick={() => onChange({ do: "set", date: today, text: stepText(ahead), done: false })}>Adiantar passo {ahead.id}</button>
        )}
        <button className={closed || waiting.length ? GHOST : `px-4 py-1.5 ${MAIN}`} onClick={() => onChange({ do: "close", date: today, closed: !closed })}>{closed ? "Reabrir dia" : "Concluir dia"}</button>
      </div>
      {error && <p role="alert" className="mt-2 text-xs text-red">{error}</p>}
      {closed || (!review && !build) ? (
        <p className="mt-3 border-t border-line pt-3">
          {closed ? "Dia fechado. " : "Nada marcado para hoje. "}
          {tomorrow && <>Amanhã: <b className="text-white">passo {tomorrow.step!.id}</b>, {tomorrow.title}</>}
        </p>
      ) : (
        <ol className="mt-3 grid gap-4 border-t border-line pt-3 md:auto-cols-fr md:grid-flow-col md:gap-0 md:divide-x md:divide-line">
          {review && (
            <Task name="Revisar" note={reviews.length > 1 ? `${reviews.filter((i) => i.done).length} de ${reviews.length}` : review.late && !review.done ? "vencida" : ""} text={review.title} done={review.done} mark={<Check done={review.done} label={review.title} onClick={() => toggle(review)} />} />
          )}
          {build && build.step!.readings.length > 0 && (
            <Task name="Ler" note="antes de construir" text={build.step!.focus ? `Procure: ${build.step!.focus}` : "As páginas do passo de hoje"} done={build.done} mark={<Icon name="book" className={`mt-0.5 size-5 shrink-0 ${build.done ? "text-green" : "text-blue"}`} />}>
              <Readings step={build.step!} />
            </Task>
          )}
          {build && (
            <Task name="Construir" note={`passo ${build.step!.id}${build.step!.min ? ` · ~${build.step!.min} min` : ""}`} text={build.title} done={build.done} mark={<Check done={build.done} label={build.title} onClick={() => toggle(build)} />}>
              {!build.done && (
                <button
                  className={`mt-1 flex items-center gap-1.5 px-3 py-1 text-[13px] ${MAIN}`}
                  onClick={() => {
                    sessionStorage.setItem(DRAFT, lesson(build.step!));
                    router.push("/");
                  }}
                >
                  <Icon name="send" className="size-3.5" />
                  Levar a aula para o chat
                </button>
              )}
            </Task>
          )}
        </ol>
      )}
    </section>
  );
}

function Task({ name, note, text, done, mark, children }: { name: string; note: string; text: string; done: boolean; mark: ReactNode; children?: ReactNode }) {
  return (
    <li className="flex min-w-0 gap-3 md:px-5 md:first:pl-0 md:last:pr-0">
      {mark}
      <div className="min-w-0 flex-1">
        <p className="text-xs text-dim"><b className={`text-[13px] ${done ? "text-green" : "text-white"}`}>{name}</b>{note && ` · ${note}`}</p>
        <p title={text} className={`mt-0.5 line-clamp-2 break-words ${done ? "text-dim" : ""}`}>{text}</p>
        {children && <div className="mt-1 text-xs">{children}</div>}
      </div>
    </li>
  );
}
