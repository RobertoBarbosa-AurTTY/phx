import { I } from "./icons.js";
import { type Row, type Seg, blankRow, fit, segsWidth } from "../text/segments.js";
import type { Theme } from "../theme.js";
import type { Tab } from "../state/types.js";
import type { Ticket } from "../lib/tickets.js";
import type { ConversationInfo } from "../claude/history.js";

export interface SidebarView {
  focused: boolean;
  cursor: number;
  /** Open demand tickets of this project; undefined when tickets are off. */
  tickets?: Ticket[];
  /** Claude's saved sessions of this folder, newest first. */
  conversations?: ConversationInfo[];
  /** Session id of the history row asking "delete?". */
  confirmDelete?: string;
}

/** "now", "5m", "3h", "2d", "4w": how long ago, in at most three columns. */
export function ago(ms: number, now = Date.now()): string {
  const m = Math.floor((now - ms) / 60_000);
  if (m < 1) return "now";
  if (m < 60) return `${m}m`;
  if (m < 60 * 24) return `${Math.floor(m / 60)}h`;
  if (m < 60 * 24 * 7) return `${Math.floor(m / 1440)}d`;
  return `${Math.floor(m / 10080)}w`;
}

export const MINI_WIDTH = 6;

/** The minimized sidebar: a thin strip of icons. */
export function buildMiniSidebar(tab: Tab, height: number, t: Theme): Row[] {
  // Two spaces each side: Nerd Font icons draw wider than one cell, so they need room to breathe.
  const icon = (text: string, fg: string, action: string): Row => ({ segs: [{ text: `  ${text}  `, fg, action }], action });
  const gap = (): Row => ({ segs: [], action: "sidebar-expand" });
  const sep = (): Row => ({ segs: [{ text: " ──── ", fg: t.line }], action: "sidebar-expand" });
  const mcpFailed = tab.mcp.some((s) => s.status === "failed");
  const mcpOk = tab.mcp.length > 0 && tab.mcp.every((s) => s.status === "connected");
  const rows: Row[] = [
    gap(),
    icon(I.expand, t.accent, "sidebar-expand"),
    gap(),
    sep(),
    gap(),
    icon(I.plus, t.green, "conv:0"),
    gap(),
    sep(),
    gap(),
    icon(I.chat, t.blue, "sidebar-expand"),
  ];
  if (tab.mcp.length) rows.push(gap(), gap(), icon(I.plug, mcpFailed ? t.red : mcpOk ? t.green : t.dim, "sidebar-expand"));
  if (tab.tasks.some((x) => x.status === "in_progress")) rows.push(gap(), gap(), icon(I.progress, t.yellow, "sidebar-expand"));
  while (rows.length < height) rows.push({ segs: [], action: "sidebar-expand" });
  return rows.slice(0, height);
}

export function buildSidebar(tab: Tab, view: SidebarView, cols: number, height: number, t: Theme): Row[] {
  // Cards: one column of margin on the left, the rounded border, one space of padding each side.
  const body = cols - 5;
  const edge = t.line;
  const row = (segs: Seg[], action?: string): Row => ({
    segs: [{ text: " " }, { text: "│", fg: edge }, { text: " " }, ...fit(segs, body), { text: " " }, { text: "│", fg: edge }],
    action,
  });
  const empty = (text: string, action?: string) => row([{ text: `  ${text}`, fg: t.dim }], action);
  const bottom = (): Row => ({ segs: [{ text: " " }, { text: `╰${"─".repeat(cols - 3)}╯`, fg: edge }] });
  /** ╭─ TITLE ──────── right ─╮ — the title and its counter live in the border itself. */
  const top = (title: string, right?: Seg, action?: string): Row => {
    const head: Seg[] = [{ text: " " }, { text: "╭─ ", fg: edge }, { text: title, fg: t.text, bold: true }, { text: " ", fg: edge }];
    const tail: Seg[] = right ? [{ text: " " }, right, { text: " ─╮", fg: edge }] : [{ text: "╮", fg: edge }];
    const fill = Math.max(1, cols - segsWidth(head) - segsWidth(tail));
    return { segs: [...head, { text: "─".repeat(fill), fg: edge }, ...tail], action };
  };
  const card = (title: string, lines: Row[], right?: Seg, action?: string): Row[] => [top(title, right, action), ...lines, bottom()];
  /** ━━━━━━━━──────── 42% */
  const meter = (label: string, used: number, total: number, color: string): Seg[] => {
    const k = total > 0 ? Math.min(1, used / total) : 0;
    const pct = `${Math.round(k * 100)}%`;
    const barW = Math.max(4, body - label.length - 2 - pct.length - 1);
    const full = Math.round(k * barW);
    return [
      { text: label, fg: t.dim },
      { text: "━".repeat(full), fg: color },
      { text: "━".repeat(barW - full), fg: t.line },
      { text: ` ${pct.padStart(4)}`, fg: t.dim },
    ];
  };
  const label = (name: string) => ({ text: name.padEnd(8), fg: t.dim });
  const indent = { text: " ".repeat(8) };

  // Lower cards first, so the leftover height goes to the history above them.
  const lower: Row[] = [];
  if (view.tickets) {
    const open = view.tickets.length;
    const lines: Row[] = [];
    if (open === 0) lines.push(empty(`${I.todo} no open requests`, "tickets"));
    for (const x of view.tickets.slice(0, 4)) {
      lines.push(row([{ text: `${I.ticket} `, fg: t.yellow }, { text: `#${x.id} `, fg: t.dim }, { text: x.title, fg: t.text }], `ticketopen:${x.id}`));
    }
    if (open > 4) lines.push(empty(`⋯  ${open - 4} more`, "tickets"));
    lower.push(...card("TICKETS", lines, open ? { text: `${open} open`, fg: t.yellow } : { text: "view", fg: t.accent }, "tickets"));
  }

  const ctx: Row[] = [];
  if (tab.contextWindow > 0) {
    const used = tab.contextUsed / tab.contextWindow;
    ctx.push(row(meter("tokens  ", tab.contextUsed, tab.contextWindow, used > 0.8 ? t.red : used > 0.5 ? t.yellow : t.accent)));
  }
  const files = tab.contextFiles.slice(-6);
  if (files.length === 0) ctx.push(row([label("files"), { text: "none yet", fg: t.dim }]));
  files.forEach((f, i) => ctx.push(row([i ? indent : label("files"), { text: `${I.file} `, fg: t.blue }, { text: f, fg: t.text }])));
  if (tab.mcp.length === 0) ctx.push(row([label("mcp"), { text: tab.sessionId ? "no servers" : "◌ 1st message", fg: t.dim }]));
  tab.mcp.slice(0, 5).forEach((s, i) => {
    const ok = s.status === "connected";
    const failed = s.status === "failed";
    ctx.push(row([i ? indent : label("mcp"), { text: `${I.plug} `, fg: ok ? t.green : failed ? t.red : t.dim }, { text: s.name, fg: ok ? t.text : t.dim }]));
  });
  lower.push(...card("CONTEXT", ctx));

  const done = tab.tasks.filter((x) => x.status === "completed").length;
  const taskLines: Row[] = [];
  if (tab.tasks.length === 0) taskLines.push(empty(`${I.todo} no tasks`));
  else taskLines.push(row(meter("", done, tab.tasks.length, t.green)));
  for (const task of tab.tasks.slice(0, 6)) {
    const [icon, color] =
      task.status === "completed" ? [I.done, t.green] : task.status === "in_progress" ? [I.progress, t.yellow] : [I.todo, t.dim];
    taskLines.push(row([{ text: `${icon} `, fg: color }, { text: task.content, fg: task.status === "completed" ? t.dim : task.status === "in_progress" ? t.white : t.text }]));
  }
  if (tab.tasks.length > 6) taskLines.push(empty(`⋯  ${tab.tasks.length - 6} more`));
  lower.push(...card("TASKS", taskLines, tab.tasks.length ? { text: `${done}/${tab.tasks.length}`, fg: t.dim } : undefined));
  if (view.focused) lower.push({ segs: fit([{ text: view.confirmDelete ? "  y delete  n keep" : "  ⏎ new  esc back", fg: t.dim }], cols) });

  // Conversations are disposable: there is no list to go back to, only a fresh start.
  // The button is a card of its own; no cell fill inside borders (it would stop half a cell short).
  const isCurrent = !tab.sessionId;
  const lit = view.focused || isCurrent;
  const btnEdge = view.focused ? t.accent : t.line;
  const btnInner = cols - 3;
  // The shortcut hint goes first when the column is too narrow for both.
  const wanted = isCurrent && tab.blocks.length ? "now" : "ctrl+n";
  const hint = btnInner >= 21 + wanted.length + 1 ? wanted : "";
  const btn = fit(
    [
      { text: lit ? "▌" : " ", fg: t.accent },
      { text: ` ${I.plus}  `, fg: lit ? t.accent : t.green },
      { text: "new conversation", fg: lit ? t.white : t.text, bold: lit },
    ],
    btnInner - (hint ? hint.length + 1 : 0),
  );
  const top0: Row[] = [
    blankRow(),
    { segs: [{ text: " " }, { text: `╭${"─".repeat(btnInner)}╮`, fg: btnEdge }], action: "conv:0" },
    { segs: [{ text: " " }, { text: "│", fg: btnEdge }, ...btn, { text: hint ? hint + " " : "", fg: t.dim }, { text: "│", fg: btnEdge }], action: "conv:0" },
    { segs: [{ text: " " }, { text: `╰${"─".repeat(btnInner)}╯`, fg: btnEdge }], action: "conv:0" },
  ];

  // The conversation history: every saved session of this folder, as many as fit.
  const list = view.conversations ?? [];
  const room = Math.max(1, height - top0.length - lower.length - 2);
  const shown = list.length > room ? list.slice(0, room - 1) : list;
  const lines: Row[] = shown.map((c) => {
    if (c.id === view.confirmDelete) {
      return row(
        [
          { text: `${I.trash} delete? `, fg: t.red, bold: true },
          { text: "y", fg: t.red, bold: true, action: `convdel-yes:${c.id}` },
          { text: " yes", fg: t.text, action: `convdel-yes:${c.id}` },
          { text: "  " },
          { text: "n", fg: t.white, bold: true, action: "convdel-no" },
          { text: " no", fg: t.text, action: "convdel-no" },
        ],
        "convdel-no",
      );
    }
    const open = c.id === tab.sessionId;
    const when = ago(c.mtime);
    // The trash icon is its own click target; the rest of the row opens the conversation.
    const tail: Seg[] = [{ text: ` ${when.padStart(3)} `, fg: t.dim }, { text: I.trash, fg: t.dim, action: `convdel:${c.id}` }];
    return row(
      [
        { text: open ? "▌" : " ", fg: t.accent },
        ...fit([{ text: c.title, fg: open ? t.white : t.text, bold: open }], body - 1 - segsWidth(tail)),
        ...tail,
      ],
      `conv:${c.id}`,
    );
  });
  if (!list.length) lines.push(empty(`${I.chat} no conversations yet`));
  if (list.length > shown.length) lines.push(empty(`⋯  ${list.length - shown.length} more`));
  const cards: Row[][] = [[top("HISTORY", list.length ? { text: String(list.length), fg: t.dim } : undefined), ...lines]];

  // Every upper card closes; the last one stretches down to the lower cards.
  const rows = [...top0];
  cards.forEach((c, i) => {
    rows.push(...c);
    if (i === cards.length - 1) {
      while (rows.length < height - lower.length - 1) rows.push(row([]));
    }
    rows.push(bottom());
  });
  while (rows.length < height - lower.length) rows.push(blankRow());
  return [...rows, ...lower].slice(0, height);
}
