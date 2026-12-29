"use client";

import { bookHref } from "@/lib/library";
import Link from "next/link";
import type { FormEvent } from "react";
import { type Change, stepText } from "@/lib/agenda";
import { addDays, type Day, isStudied, type Item, nextDay, type Schedule, type Step, weekday } from "@/lib/schedule";
import { Icon } from "../icons";

const WEEK = ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"];
const MONTHS = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
const WEEKS = 5;
/** One per stage of the course, in order. Green is left for what is done. */
export const STAGE_COLOR = ["#338ced", "#e76624", "#00a888", "#9887ef", "#d28e05", "#e24d8b", "#45b5d6"];
const HOLLOW = "border border-text";
const INK = { step: "text-accent", review: "text-yellow", own: "text-blue" };
const NAV = "rounded px-2 py-1 text-xs text-dim hover:bg-selected hover:text-white";
export const MAIN = "shrink-0 rounded-box bg-accent font-bold text-bg hover:brightness-110";
export const EMPTY: Day = { studied: [], items: [], closed: false };

export const longDay = (d: string) => `${WEEK[weekday(d)]}, ${Number(d.slice(8))} de ${MONTHS[Number(d.slice(5, 7)) - 1]}`;
export const shortDay = (d: string) => `${d.slice(8)}/${d.slice(5, 7)}`;
export const count = (items: Item[]) => `${items.filter((i) => i.done).length}/${items.length}`;

/** Five weeks from the last one on. The step of each day is a ribbon in the color of its stage; a click opens the day. */
export function Calendar({ schedule, page, onPage, onPick }: { schedule: Schedule; page: number; onPage: (page: number) => void; onPick: (date: string) => void }) {
  const { today, days, stage } = schedule;
  const dates = Array.from({ length: WEEKS * 7 }, (_, i) => addDays(firstDay(today), page * WEEKS * 7 + i));
  const [from, to] = [dates[0]!, dates.at(-1)!];
  const [a, b] = [from, to].map((d) => MONTHS[Number(d.slice(5, 7)) - 1]);
  const [y, z] = [from.slice(0, 4), to.slice(0, 4)];
  const title = a === b ? `${a} ${z}` : y === z ? `${a} – ${b} ${z}` : `${a} ${y} – ${b} ${z}`;

  return (
    <section aria-labelledby="month" className="flex min-h-[30rem] min-w-0 flex-col rounded-box border border-line bg-panel p-4 xl:min-h-0">
      <div className="mb-2 flex items-center gap-1">
        <h2 id="month" aria-live="polite" className="flex-1 text-base font-bold text-white">{title}</h2>
        <button aria-label="Semanas anteriores" className={NAV} onClick={() => onPage(page - 1)}><Icon name="prev" className="size-4" /></button>
        <button className={NAV} onClick={() => onPage(0)}>hoje</button>
        <button aria-label="Próximas semanas" className={NAV} onClick={() => onPage(page + 1)}><Icon name="next" className="size-4" /></button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto p-0.5">
        <div className="grid h-full grid-cols-7 gap-1.5" style={{ gridTemplateRows: `auto repeat(${WEEKS}, minmax(2.25rem, 1fr))` }}>
          {WEEK.map((n) => (
            <span key={n} className="pl-2 text-xs text-dim">{n.slice(0, 3)}</span>
          ))}
          {dates.map((date, i) => (
            <Cell key={date} date={date} day={days[date]} today={today} named={i === 0 || date.endsWith("-01")} onPick={() => onPick(date)} />
          ))}
        </div>
      </div>
      <ul className="mt-3 flex flex-wrap gap-x-5 gap-y-1 text-xs text-dim">
        {[
          ["passo, na cor da etapa", STAGE_COLOR[stage]],
          ["revisão", undefined],
          ["sua atividade", "var(--color-text)"],
          ["feito", "var(--color-green)"],
        ].map(([label, color]) => (
          <li key={label} className="flex items-center gap-1.5">
            <i className={`h-1.5 w-5 rounded-full ${color ? "" : HOLLOW}`} style={{ background: color }} />
            {label}
          </li>
        ))}
        <li className="flex items-center gap-1.5"><Icon name="flag" className="size-3.5" />marco</li>
      </ul>
    </section>
  );
}

/** Monday of the last week: the calendar opens there. */
const firstDay = (today: string) => addDays(today, -weekday(today) - 7);
/** The page of the calendar where a date is. */
export const pageOf = (date: string, today: string) => Math.floor((Date.parse(date) - Date.parse(firstDay(today))) / 86_400_000 / (WEEKS * 7));

function Cell({ date, day = EMPTY, today, named, onPick }: { date: string; day?: Day; today: string; named: boolean; onPick: () => void }) {
  const studied = isStudied(day, date < today);
  const tone = studied
    ? `bg-green/15 font-bold text-green ${date === today ? "border-green" : "border-transparent"}`
    : date === today
      ? "border-accent bg-accent/15 font-bold text-accent"
      : date < today
        ? "border-transparent text-dim/60"
        : "border-transparent bg-raised";
  const flag = day.milestone;
  const label = [longDay(date), date === today && "hoje", studied && "estudado", flag !== undefined && `marco ${flag + 1}`, day.items.length > 0 && `${count(day.items).replace("/", " de ")} feitas`].filter(Boolean).join(", ");
  return (
    <button
      onClick={onPick}
      aria-label={label}
      aria-haspopup="dialog"
      aria-current={date === today ? "date" : undefined}
      style={flag === undefined ? undefined : { borderColor: STAGE_COLOR[flag] }}
      className={`relative flex min-w-0 items-start justify-between rounded-box border px-2 py-1.5 text-left text-[13px] leading-4 hover:border-dim ${tone}`}
    >
      {named ? `${Number(date.slice(8))} ${MONTHS[Number(date.slice(5, 7)) - 1]!.slice(0, 3)}` : Number(date.slice(8))}
      <span className="flex gap-1">
        {flag !== undefined && <span style={{ color: STAGE_COLOR[flag] }}><Icon name="flag" className="size-4" /></span>}
        {studied && <Icon name="check" className="size-4" />}
      </span>
      <span className="absolute inset-x-2 bottom-1.5 flex gap-1">
        {day.items.slice(0, 5).map((i) => (
          <i key={`${i.kind}${i.from}${i.text}`} className={`h-1.5 flex-1 rounded-full ${i.done || i.kind !== "review" ? "" : HOLLOW}`} style={{ background: i.done ? "var(--color-green)" : i.step ? STAGE_COLOR[i.step.stage] : i.kind === "own" ? "var(--color-text)" : undefined }} />
        ))}
      </span>
    </button>
  );
}

/** One day: what to do, what was done, and closing it. Esc, the ✕ or a click outside closes the window. */
export function DayPopup({ date, schedule, error, onChange, onClose }: { date: string; schedule: Schedule; error?: string; onChange: (c: Change) => void; onClose: () => void }) {
  const { today, ahead, stages } = schedule;
  const { items, studied, closed, milestone } = schedule.days[date] ?? EMPTY;
  const future = date > today;
  const waiting = items.filter((i) => !i.done).length;
  const away = Math.abs(Math.round((Date.parse(date) - Date.parse(today)) / 86_400_000));
  const when = !away ? "hoje" : away === 1 ? (future ? "amanhã" : "ontem") : future ? `em ${away} dias` : `há ${away} dias`;
  const next = nextDay(today);
  const pull = date === today && !closed && !items.some((i) => i.kind === "step" && !i.done) ? ahead : undefined;

  const add = (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    const form = e.currentTarget;
    const text = String(new FormData(form).get("text")).replace(/\s+/g, " ").trim();
    if (!text) return;
    form.reset();
    if (!items.some((i) => i.text === text)) onChange({ do: "set", date, text, done: false });
  };

  return (
    <dialog
      ref={(el) => {
        if (el && !el.open) el.showModal();
      }}
      aria-labelledby="day-title"
      onClose={onClose}
      onClick={(e) => e.target === e.currentTarget && e.currentTarget.close()}
      className="m-auto max-h-[min(40rem,calc(100dvh-3rem))] w-[min(36rem,calc(100vw-2rem))] rounded-lg border border-line bg-panel p-0 text-[13px] text-text shadow-2xl shadow-black/70 backdrop:bg-black/60"
    >
      <div className="flex max-h-[inherit] flex-col p-5">
        <div className="flex items-center gap-3">
          <div className="min-w-0 flex-1">
            <p className={`text-xs ${closed ? "text-green" : date === today ? "font-bold text-accent" : "text-dim"}`}>{when}{closed && " · concluído"}{milestone !== undefined && ` · marco ${milestone + 1}: ${stages[milestone]!.name}`}</p>
            <h2 id="day-title" className="text-lg font-bold text-white">{longDay(date)}</h2>
          </div>
          {items.length > 0 && <Ring done={items.length - waiting} total={items.length} />}
          <form method="dialog" className="self-start">
            <button aria-label="Fechar" className="group rounded p-1 hover:bg-selected">
              <Icon name="close" glow="red" className="size-4" />
            </button>
          </form>
        </div>

        <ul className="mt-3 min-h-16 flex-1 divide-y divide-line overflow-y-auto">
          {studied.map((t) => (
            <li key={t} className="flex gap-3 py-2.5">
              <Icon name="done" className="mt-0.5 size-5 shrink-0 text-green" />
              <div className="min-w-0">
                <p className="text-xs text-green">estudado com o Tutor</p>
                <p className="text-white">{t}</p>
              </div>
            </li>
          ))}
          {items.map((i) => (
            <Activity key={`${i.kind}${i.from}${i.text}`} item={i} date={date} locked={closed || (future && i.kind !== "own")} closed={closed} onChange={onChange} later={nextDay(future ? date : today)} />
          ))}
          {!items.length && !studied.length && <li className="py-3 text-dim">{closed ? "Dia marcado como estudado." : "Nada registrado neste dia."}</li>}
        </ul>

        {!closed && date >= today && (
          <form onSubmit={add} className="mt-2 flex items-center gap-3 rounded-box border border-line px-3 text-dim focus-within:border-accent">
            <Icon name="plus" className="size-4 shrink-0" />
            <input name="text" autoComplete="off" maxLength={140} aria-label="Nova atividade" placeholder="adicionar atividade" className="min-w-0 flex-1 bg-transparent py-2 text-white outline-none placeholder:text-dim" />
          </form>
        )}
        {error && <p role="alert" className="mt-2 text-xs text-red">{error}</p>}
        <div className="mt-3 flex flex-wrap items-center gap-3">
          <p className="min-w-0 flex-1 text-xs text-dim">
            {closed
              ? "Dia concluído."
              : future
                ? items.some((i) => i.kind !== "own") && "Passos e revisões abrem no dia. Terminou antes? Adiante pelas atividades de hoje."
                : date < today
                  ? !studied.length && "Estudou e não marcou?"
                  : waiting
                    ? `O que faltar vai para ${WEEK[weekday(next)]!.slice(0, 3)}, ${shortDay(next)}.`
                    : items.length > 0 && "Tudo feito por hoje."}
          </p>
          {pull && (
            <button className="shrink-0 rounded-box border border-line px-3 py-1.5 hover:bg-selected" onClick={() => onChange({ do: "set", date, text: stepText(pull), done: false })}>
              Adiantar passo {pull.id}
            </button>
          )}
          {closed ? (
            <button className="shrink-0 rounded-box border border-line px-3 py-1.5 hover:bg-selected" onClick={() => onChange({ do: "close", date, closed: false })}>Reabrir dia</button>
          ) : (
            !future && (date === today || !studied.length) && <button className={`px-4 py-1.5 ${MAIN}`} onClick={() => onChange({ do: "close", date, closed: true })}>Concluir dia</button>
          )}
        </div>
      </div>
    </dialog>
  );
}

function Activity({ item, date, locked, closed, later, onChange }: { item: Item; date: string; locked: boolean; closed: boolean; later: string; onChange: (c: Change) => void }) {
  const { kind, text, title, done, step, late, from } = item;
  const label = kind === "own" ? "minha atividade" : kind === "review" ? `revisão${late ? " · vencida" : ""}` : `passo ${step!.id}${step!.min ? ` · ~${step!.min} min` : ""}`;
  return (
    <li className="flex gap-3 py-2.5">
      <Check done={done} label={title} disabled={locked} onClick={() => onChange({ do: "set", date, text, done: !done, from })} />
      <div className="min-w-0 flex-1">
        <p className={`text-xs ${INK[kind]}`}>{label}</p>
        <p className={`break-words ${done ? "text-dim" : "text-white"}`}>{title}</p>
        {step && step.readings.length > 0 && (
          <div className="mt-1.5 border-l-2 border-line pl-2.5 text-xs">
            {step.focus && <p className="text-dim">leia antes, procurando: {step.focus}</p>}
            <Readings step={step} />
          </div>
        )}
      </div>
      {kind === "own" && !done && !closed && (
        <div className="flex shrink-0 items-start text-xs text-dim">
          <button className="rounded px-1.5 py-0.5 hover:bg-selected hover:text-white" onClick={() => onChange({ do: "set", date: later, text, done: false, from })}>adiar</button>
          <button aria-label={`Excluir ${title}`} className="group rounded p-1 hover:bg-selected" onClick={() => onChange({ do: "remove", date: from!, text })}>
            <Icon name="trash" glow="red" className="size-3.5" />
          </button>
        </div>
      )}
    </li>
  );
}

export function Check({ done, label, disabled, onClick }: { done: boolean; label: string; disabled?: boolean; onClick: () => void }) {
  return (
    <button role="checkbox" aria-checked={done} aria-label={label} disabled={disabled} onClick={onClick} className={`mt-0.5 grid size-5 shrink-0 place-content-center rounded-full border-2 text-bg disabled:cursor-default disabled:opacity-50 ${done ? "border-green bg-green" : "border-dim enabled:hover:border-green"}`}>
      {done && <Icon name="check" className="size-3.5" />}
    </button>
  );
}

/** The pages to read for a step, open in the library. */
export function Readings({ step }: { step: Step }) {
  return step.readings.map((r) => (
    // the window is closed first: open on a page left behind, it would block the next one
    <Link key={`${r.slug}${r.page}`} href={bookHref(r.slug, r.page)} onClick={(e) => e.currentTarget.closest("dialog")?.close()} className="mt-0.5 flex w-fit items-center gap-1.5 rounded text-blue hover:underline">
      <Icon name="book" className="size-3.5 shrink-0" />
      {r.label}
    </Link>
  ));
}

function Ring({ done, total }: { done: number; total: number }) {
  const length = 2 * Math.PI * 20;
  return (
    <svg viewBox="0 0 48 48" role="img" aria-label={`${done} de ${total} feitas`} className="size-12 shrink-0">
      <circle cx="24" cy="24" r="20" fill="none" strokeWidth="4" className="stroke-selected" />
      {done > 0 && <circle cx="24" cy="24" r="20" fill="none" strokeWidth="4" strokeLinecap="round" strokeDasharray={length} strokeDashoffset={length * (1 - done / total)} transform="rotate(-90 24 24)" className="stroke-green transition-[stroke-dashoffset] duration-300" />}
      <text x="24" y="28" textAnchor="middle" className="fill-white text-[11px] font-bold">{done}/{total}</text>
    </svg>
  );
}
