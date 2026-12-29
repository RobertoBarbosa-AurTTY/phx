/** The ctrl+h panel, in two tabs: today's requests of every AI (lib/history.ts) and the finished tickets. */
import type { History } from "../../lib/history.js";
import { type Ticket, shortWhen, ticketStats } from "../../lib/tickets.js";
import { type Row, type Seg, blankRow } from "../../text/segments.js";
import type { Theme } from "../../theme.js";
import { I } from "../icons.js";
import { boxRows } from "../chrome.js";
import { type OverlayContext, boxWidths } from "./context.js";
import { clock, compact, pad2 } from "../../lib/format.js";

const time = (iso: string) => clock(new Date(iso));
const dur = (ms: number) => (ms <= 0 ? "" : ms < 60_000 ? `${Math.round(ms / 1000)}s` : `${Math.floor(ms / 60_000)}m${String(Math.round((ms % 60_000) / 1000)).padStart(2, "0")}s`);
const tokens = (n: number) => (n <= 0 ? "" : compact(n));
const minutes = (m: number) => (m < 60 ? `${m}m` : `${Math.floor(m / 60)}h${pad2(m % 60)}`);
const cut = (s: string, w: number) => (s.length > w ? s.slice(0, w - 1) + "…" : s.padEnd(w));

export type HistoryTab = "requests" | "tickets";

/**
 * How many request lines fit on screen. Besides them the overlay takes 3 blank rows above it
 * (screen.ts), 2 of border, 2 of tab bar, 2 of header, 2 for the "older/newer" markers and the
 * tail (rule, one row per AI, blank, hint).
 */
export const historyRoom = (h: History, chatH: number) => Math.max(3, chatH - 3 - 2 - 2 - 2 - 2 - (h.summary.length + 3));

/** Ticket lines that fit: same frame, and a tail of rule, summary, blank, hint. */
export const ticketRoom = (chatH: number) => Math.max(3, chatH - 3 - 2 - 2 - 2 - 2 - 4);
export const ticketMaxScroll = (n: number, chatH: number) => Math.max(0, n - ticketRoom(chatH));

/** " requests 14 │ tickets 6 ": the active one as a pill; each is a click target. */
function tabBar(active: HistoryTab, counts: Record<HistoryTab, number>, inner: number, t: Theme): Row[] {
  const tab = (id: HistoryTab, label: string): Seg[] => {
    const on = id === active;
    return [
      { text: ` ${label} `, fg: on ? t.bg : t.text, bg: on ? t.accent : undefined, bold: on, action: `histtab:${id}` },
      { text: ` ${counts[id]} `, fg: on ? t.accent : t.dim, action: `histtab:${id}` },
    ];
  };
  return [
    { segs: [...tab("requests", "requests"), { text: "  " }, ...tab("tickets", "tickets"), { text: "   tab switches", fg: t.dim }] },
    { segs: [{ text: "─".repeat(inner), fg: t.line }] },
  ];
}

/** The largest scroll (lines hidden below the newest one). */
export const historyMaxScroll = (h: History, chatH: number) => Math.max(0, h.lines.length - historyRoom(h, chatH));

/** `scroll` = how many of the newest lines are hidden below (0 shows the newest). */
export function historyRows(h: History, scroll: number, ctx: OverlayContext, tab: HistoryTab = "requests", ticketScroll = 0): Row[] {
  const { t, chatOuterW, chatH } = ctx;
  const boxW = Math.max(boxWidths(ctx).boxW, Math.min(100, chatOuterW - 4));
  const inner = boxW - 4;
  const bar = tabBar(tab, { requests: h.lines.length, tickets: ctx.historyTickets.length }, inner, t);
  if (tab === "tickets") return boxRows(`history · tickets of ${ctx.project}`, [...bar, ...ticketBody(ctx.historyTickets, ticketScroll, inner, chatH, t)], chatOuterW, t, boxW);
  const aiW = 22;
  const durW = 7;
  const tokW = 8;
  const whereW = Math.max(10, inner - 6 - aiW - tokW - durW - 2);
  const head: Row[] = [
    {
      segs: [
        { text: "time  ", fg: t.dim },
        { text: cut("AI", aiW), fg: t.dim },
        { text: cut("where", whereW), fg: t.dim },
        { text: "tokens".padStart(tokW), fg: t.dim },
        { text: "duration".padStart(durW + 2), fg: t.dim },
      ],
    },
    { segs: [{ text: "─".repeat(inner), fg: t.line }] },
  ];
  const tail: Row[] = [{ segs: [{ text: "─".repeat(inner), fg: t.line }] }];
  for (const r of h.summary) {
    tail.push({
      segs: [
        { text: cut(r.ai, 10), fg: t.text },
        { text: `${time(r.first)}–${time(r.last)}`, fg: t.white },
        { text: `  ${r.requests} request${r.requests === 1 ? "" : "s"}`, fg: t.dim },
        { text: r.tokens ? ` · ${compact(r.tokens)} tokens` : "", fg: t.dim },
      ],
    });
  }
  tail.push(blankRow(), { segs: [{ text: cut("↑↓ pgup pgdn scroll · home first · end last · esc closes", inner), fg: t.dim }] });

  const room = historyRoom(h, chatH);
  const end = h.lines.length - Math.min(scroll, historyMaxScroll(h, chatH));
  const start = Math.max(0, end - room);
  const shown = h.lines.slice(start, end);
  const body: Row[] = [...bar, ...head];
  body.push({ segs: [{ text: start ? `↑ ${start} older` : "", fg: t.dim }] });
  if (!h.lines.length) body.push({ segs: [{ text: "no requests today", fg: t.dim }] });
  for (const l of shown) {
    body.push({
      segs: [
        { text: `${time(l.at)} `, fg: t.white },
        { text: ` ${cut(l.ai, aiW - 1)}`, fg: l.ok ? t.text : t.red },
        { text: cut(l.where, whereW), fg: t.dim },
        { text: tokens(l.tokens).padStart(tokW), fg: t.white },
        { text: dur(l.ms).padStart(durW + 2), fg: t.dim },
      ],
    });
  }
  body.push({ segs: [{ text: end < h.lines.length ? `↓ ${h.lines.length - end} newer` : "", fg: t.dim }] });
  return boxRows(`today's history · ${h.day.split("-").reverse().join("/")}`, [...body, ...tail], chatOuterW, t, boxW);
}

/** Finished and cancelled tickets of the project, newest first: when, how long, what. */
function ticketBody(all: Ticket[], scroll: number, inner: number, chatH: number, t: Theme): Row[] {
  const list = [...all].sort((a, b) => (b.delivered ?? b.updated).localeCompare(a.delivered ?? a.updated));
  const idW = 6;
  const whenW = 13;
  const durW = 8;
  const titleW = Math.max(10, inner - 2 - idW - whenW - durW);
  const rows: Row[] = [
    {
      segs: [
        { text: "  " },
        { text: cut("#", idW), fg: t.dim },
        { text: cut("ticket", titleW), fg: t.dim },
        { text: cut("closed", whenW), fg: t.dim },
        { text: "took".padStart(durW), fg: t.dim },
      ],
    },
    { segs: [{ text: "─".repeat(inner), fg: t.line }] },
  ];
  const room = ticketRoom(chatH);
  const start = Math.min(scroll, ticketMaxScroll(list.length, chatH));
  const shown = list.slice(start, start + room);
  rows.push({ segs: [{ text: start ? `↑ ${start} newer` : "", fg: t.dim }] });
  if (!list.length) rows.push({ segs: [{ text: "no finished tickets in this project yet", fg: t.dim }] });
  for (const x of shown) {
    const done = x.status === "done";
    const took = x.minutes === undefined ? "" : minutes(x.minutes);
    rows.push({
      segs: [
        { text: `${done ? I.done : I.close} `, fg: done ? t.green : t.red },
        { text: cut(`#${x.id}`, idW), fg: t.dim },
        { text: cut(x.title, titleW - 1) + " ", fg: done ? t.text : t.dim },
        { text: cut(shortWhen(x.delivered ?? x.updated), whenW), fg: t.dim },
        { text: took.padStart(durW), fg: t.white },
      ],
      action: `ticketopen:${x.id}`,
    });
  }
  const below = list.length - start - shown.length;
  rows.push({ segs: [{ text: below > 0 ? `↓ ${below} older` : "", fg: t.dim }] });

  const stats = ticketStats(list);
  const cancelled = list.filter((x) => x.status === "cancelled").length;
  const fmt = (m?: number) => (m === undefined ? "–" : minutes(m));
  rows.push(
    { segs: [{ text: "─".repeat(inner), fg: t.line }] },
    {
      segs: [
        { text: `${stats.delivered} done`, fg: t.green },
        { text: " · ", fg: t.dim },
        { text: `${cancelled} cancelled`, fg: cancelled ? t.red : t.dim },
        { text: " · median ", fg: t.dim },
        { text: fmt(stats.median), fg: t.white },
        { text: " · average ", fg: t.dim },
        { text: fmt(stats.average), fg: t.white },
      ],
    },
    blankRow(),
    { segs: [{ text: cut("↑↓ pgup pgdn scroll · click opens · esc closes", inner), fg: t.dim }] },
  );
  return rows;
}
