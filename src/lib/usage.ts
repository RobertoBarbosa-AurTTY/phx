/**
 * Usage history: one line per answer in ~/.local/state/phoenix-a/usage.jsonl
 * (model, tokens, cost, time). Sync uploads it so /spending sees every computer;
 * without a database /spending reads only this file.
 */
import { randomUUID } from "node:crypto";
import type { UsageRow } from "./syncStore.js";
import { compact, dayMonth, money } from "./format.js";
import { appendJsonl, readJsonl } from "./jsonl.js";
import { statePath } from "./paths.js";

export const usageFile = statePath("usage.jsonl");

export function recordUsage(row: Omit<UsageRow, "id" | "at">, file = usageFile): void {
  const full: UsageRow = { id: randomUUID(), at: new Date().toISOString(), ...row };
  try {
    appendJsonl(file, full);
  } catch {
    // History is a convenience; never break a turn over it.
  }
}

export function readUsage(file = usageFile): UsageRow[] {
  return readJsonl(file);
}

export interface UsageReport {
  days: number;
  answers: number;
  /** Total of the answers that have a price (DeepSeek); plan-billed answers count as 0. */
  costUsd: number;
  byDay: { day: string; cost: number; answers: number }[];
  byModel: { model: string; provider: string; answers: number; cost: number; tokens: number; avgSeconds: number }[];
  byMachine: { machine: string; answers: number; cost: number }[];
  /** Busiest minute of the free model (SandBase allows 30 requests per minute). */
  freePeakPerMinute: number;
  errors: number;
}

/** Sums the rows of the last `days` days. Pure: tests feed it rows directly. */
export function summarize(rows: UsageRow[], days: number, now = new Date()): UsageReport {
  const since = new Date(now);
  since.setHours(0, 0, 0, 0);
  since.setDate(since.getDate() - (days - 1));
  const recent = rows.filter((r) => new Date(r.at) >= since && new Date(r.at) <= now);

  const byDay = new Map<string, { cost: number; answers: number }>();
  for (let i = 0; i < days; i++) {
    const d = new Date(since);
    d.setDate(since.getDate() + i);
    byDay.set(dayMonth(d), { cost: 0, answers: 0 });
  }
  const byModel = new Map<string, { provider: string; answers: number; cost: number; tokens: number; ms: number }>();
  const byMachine = new Map<string, { answers: number; cost: number }>();
  const freeMinutes = new Map<string, number>();
  let cost = 0;
  let errors = 0;
  for (const r of recent) {
    const c = r.cost_usd ?? 0;
    cost += c;
    if (!r.ok) errors++;
    const day = byDay.get(dayMonth(new Date(r.at)));
    if (day) {
      day.cost += c;
      day.answers++;
    }
    const m = byModel.get(r.model) ?? { provider: r.provider, answers: 0, cost: 0, tokens: 0, ms: 0 };
    m.answers++;
    m.cost += c;
    m.tokens += r.tokens_in + r.tokens_out + r.cache_read;
    m.ms += r.duration_ms;
    byModel.set(r.model, m);
    const k = byMachine.get(r.machine) ?? { answers: 0, cost: 0 };
    k.answers++;
    k.cost += c;
    byMachine.set(r.machine, k);
    if (r.provider === "free") {
      const minute = r.at.slice(0, 16);
      freeMinutes.set(minute, (freeMinutes.get(minute) ?? 0) + 1);
    }
  }
  return {
    days,
    answers: recent.length,
    costUsd: cost,
    byDay: [...byDay].map(([day, v]) => ({ day, ...v })),
    byModel: [...byModel]
      .map(([model, v]) => ({ model, provider: v.provider, answers: v.answers, cost: v.cost, tokens: v.tokens, avgSeconds: v.answers ? v.ms / v.answers / 1000 : 0 }))
      .sort((a, b) => b.answers - a.answers),
    byMachine: [...byMachine].map(([machine, v]) => ({ machine, ...v })).sort((a, b) => b.answers - a.answers),
    freePeakPerMinute: Math.max(0, ...freeMinutes.values()),
    errors,
  };
}


/** The /spending message, in the chat's Markdown (tables and a ```chart block). */
export function reportMarkdown(r: UsageReport, source: string): string {
  if (!r.answers) return `**Spending · last ${r.days} days**\n\nNo answers recorded yet: history counts from this version on. Source: ${source}.`;
  const lines = [
    `**Spending · last ${r.days} days** · ${r.answers} answers · ${money(r.costUsd)} paid${r.errors ? ` · ${r.errors} with errors` : ""}`,
    "",
  ];
  const paidDays = r.byDay.filter((d) => d.cost > 0);
  lines.push("```chart", paidDays.length ? "title: spending per day (US$)" : "title: answers per day");
  for (const d of r.byDay) lines.push(`${d.day}: ${paidDays.length ? Number(d.cost.toFixed(4)) : d.answers}`);
  lines.push("```", "");
  lines.push("| model | answers | tokens | avg time | cost |", "|---|---:|---:|---:|---:|");
  for (const m of r.byModel) lines.push(`| ${m.model} | ${m.answers} | ${compact(m.tokens)} | ${m.avgSeconds.toFixed(1)} s | ${m.provider === "deepseek" ? money(m.cost) : m.provider === "free" ? "free" : "plan"} |`);
  if (r.byMachine.length > 1 || r.byMachine[0]?.machine) {
    lines.push("", "| computer | answers | cost |", "|---|---:|---:|");
    for (const k of r.byMachine) lines.push(`| ${k.machine} | ${k.answers} | ${money(k.cost)} |`);
  }
  if (r.freePeakPerMinute) {
    const pct = Math.round((r.freePeakPerMinute / 30) * 100);
    lines.push("", `${pct >= 80 ? "> [!WARNING]" : "> [!NOTE]"}`, `> Free (SandBase): peak of ${r.freePeakPerMinute} request${r.freePeakPerMinute === 1 ? "" : "s"} in one minute, ${pct}% of the 30/min limit.`);
  }
  lines.push("", `Claude is billed by the plan and shows as "plan". Source: ${source}.`);
  return lines.join("\n");
}
