import { isOrchestrator } from "../providers/models.js";
import { freeDailyLimit, freeWarnAt } from "../lib/freeQuota.js";
import { type Row, type Seg, fit, graphemes, segsWidth, width, wrapSegs } from "../text/segments.js";
import { I } from "./icons.js";
import { shortModel } from "../lib/system.js";
import type { Theme } from "../theme.js";
import type { AppState, ReplyRef, Tab } from "../state/types.js";
import type { PlanLimits } from "../claude/session.js";
import type { Editor } from "./editor.js";
import { compact, elapsed, usd } from "../lib/format.js";

export function headerRows(state: AppState, cols: number, t: Theme, frame: string): Row[] {
  const segs: Seg[] = [
    { text: " ✻ Phoenix A", fg: t.accent, bold: true },
    { text: "  │  ", fg: t.line },
  ];
  state.tabs.forEach((tab, i) => {
    const active = i === state.active;
    const busy = tab.permission && !active ? ` ${I.alert}` : tab.busy && !active ? ` ${frame}` : tab.unread && !active ? " ●" : "";
    segs.push({ text: `[${i + 1}] ${tab.name}${busy}`, fg: active ? t.white : t.dim, bold: active, action: `tab:${i}` });
    // Close button, only when there is another tab to fall back to.
    if (state.tabs.length > 1) segs.push({ text: " " }, { text: I.close, fg: active ? t.red : t.dim, action: `tabclose:${i}` });
    segs.push({ text: "   " });
  });
  segs.push({ text: ` ${I.plus} `, fg: t.green, action: "newtab" });
  const right: Seg[] = [{ text: `${I.help} `, fg: t.blue, action: "help" }, { text: "F1 help", fg: t.dim, action: "help" }, { text: " " }];
  return [
    { segs: spread(segs, right, cols, t.bg), bg: t.bg },
    { segs: [{ text: "─".repeat(cols), fg: t.line }], bg: t.bg },
  ];
}

const EFFORT_LABEL: Record<string, string> = { low: "low", medium: "medium", high: "high", xhigh: "very high", max: "max" };
/** A level icon per effort, so the setting reads at a glance. */
const EFFORT_ICON: Record<string, string> = { low: "◔", medium: "◑", high: "◕", xhigh: "●", max: "●" };

/** "42m", "4h", "thu": when a plan window resets (epoch seconds). */
export function resetsIn(at: number, now = Date.now()): string {
  const min = Math.max(0, Math.round((at * 1000 - now) / 60_000));
  if (min < 60) return `${min}m`;
  if (min < 24 * 60) return `${Math.round(min / 60)}h`;
  return new Date(at * 1000).toLocaleString("en-US", { weekday: "short" }).toLowerCase();
}

export interface StatusApp {
  defaultModel?: string;
  effort: string;
  limits?: PlanLimits;
  agent?: string;
  deepseek?: DeepseekView;
  free?: boolean;
  freeUsed?: number;
  sync?: "off" | "idle" | "running" | "error";
  /** Spinner frame, shown in the mode pill while the tab is busy. */
  spinner?: string;
  /** DeepClaude's economy (DeepSeek routing, from 70% of the week) is on; off = plain Claude. */
  economy?: boolean;
  now?: number;
}

/**
 * The bottom bar, in groups: mode+agent pill · model+effort · context · tokens · plan  …  branch · sync · ^k.
 * Narrow terminals drop whole groups (hints, resets, tokens, branch, session) instead of cutting one in half.
 */
export function statusRow(tab: Tab, cols: number, t: Theme, app: StatusApp): Row {
  const bg = t.statusBg;
  const now = app.now ?? Date.now();
  const gap: Seg = { text: "   " };
  const agent = tab.mode === "agent";

  // Mode and agent as one two-tone pill; while busy it carries the spinner and the turn's time.
  const modeColor = agent ? t.accent : t.blue;
  const agentColor = app.agent ? t.purple : t.line;
  const since = tab.busy ? [...tab.blocks].reverse().find((b) => b.kind === "user")?.at : undefined;
  const modeText = tab.busy ? ` ${app.spinner ?? "◐"} ${agent ? "AGENT" : "CHAT"}${since ? " " + elapsed(now - since) : ""} ` : agent ? " AGENT " : " CHAT ";
  const pill: Seg[] = [
    { text: I.capL, fg: modeColor, action: "mode" },
    { text: modeText, fg: t.bg, bg: modeColor, bold: true, action: "mode" },
    { text: I.capR, fg: modeColor, bg: agentColor, action: "agents" },
    { text: ` ${I.agent} ${app.agent ?? "default"} ▾ `, fg: app.agent ? t.bg : t.text, bg: agentColor, bold: true, action: "agents" },
    { text: I.capR, fg: agentColor, action: "agents" },
  ];

  const effortColor = app.effort === "low" ? t.green : app.effort === "high" || app.effort === "xhigh" || app.effort === "max" ? t.yellow : t.text;
  // DeepClaude is plain Claude until the economy turns on; the name says which one is running.
  const name = shortModel(tab.model ?? app.defaultModel);
  const deep = isOrchestrator(tab.model ?? app.defaultModel);
  const model: Seg[] = [
    { text: `${deep && !app.economy ? name.replace(/^deepclaude/, "claude") : name} ▾`, fg: t.white, action: "models" },
    ...(deep && app.economy ? [{ text: " economy", fg: t.green, action: "models" }] : []),
    { text: "  " },
    { text: EFFORT_ICON[app.effort] ?? "◑", fg: t.yellow, action: "effort" },
    { text: ` ${EFFORT_LABEL[app.effort] ?? app.effort}`, fg: effortColor, action: "effort" },
  ];

  // Context: absolute numbers; a new conversation shows a dash instead of an empty bar.
  const pct = tab.contextWindow ? Math.min(1, tab.contextUsed / tab.contextWindow) : 0;
  const ctx = (cells: number): Seg[] => {
    if (!tab.contextUsed) return [{ text: "ctx —", fg: t.dim }];
    const filled = Math.max(1, Math.round(pct * cells));
    const color = pct > 0.9 ? t.red : pct > 0.7 ? t.yellow : t.green;
    return [
      { text: "ctx ", fg: t.dim },
      { text: "━".repeat(filled), fg: color },
      { text: "━".repeat(cells - filled), fg: t.line },
      { text: ` ${compact(tab.contextUsed)}`, fg: t.text },
      { text: `/${compact(tab.contextWindow)}`, fg: t.dim },
    ];
  };

  // Tokens in, out, and the cache hit (prompt tokens served from the provider's cache).
  const idle = !tab.tokensIn && !tab.tokensOut;
  const tokens: Seg[] = [{ text: `↑${compact(tab.tokensIn)} ↓${compact(tab.tokensOut)}`, fg: idle ? t.dim : t.text }];
  if (tab.tokensIn > 0) {
    const hit = tab.cacheRead / tab.tokensIn;
    const color = hit >= 0.5 ? t.green : hit > 0 ? t.yellow : t.dim;
    tokens.push({ text: `  ${I.flash}`, fg: color }, { text: `${Math.round(hit * 100)}%`, fg: color });
  }

  const usage = (resets: boolean, session: boolean): Seg[] =>
    app.deepseek
      ? deepseekSegs(app.deepseek, tab.costUsd ?? 0, t)
      : app.free
        ? [{ text: `${I.gauge} free ${app.freeUsed ?? 0}/${freeDailyLimit()}`, fg: (app.freeUsed ?? 0) >= freeDailyLimit() ? t.red : (app.freeUsed ?? 0) >= freeWarnAt() ? t.yellow : t.green }]
        : limitSegs(app.limits, t, { resets, session, now });

  const sync: Seg[] =
    app.sync && app.sync !== "off"
      ? [{ text: app.sync === "error" ? `${I.sync} offline` : I.sync, fg: app.sync === "error" ? t.red : app.sync === "running" || tab.busy ? t.accent : t.dim, action: "sync" }]
      : [];
  const branch: Seg[] = tab.branch ? [{ text: `${I.branch} ${tab.branch}`, fg: t.purple }] : [];

  const join = (groups: Seg[][]): Seg[] => groups.filter((g) => g.length).flatMap((g, i) => (i ? [gap, ...g] : g));
  // From the fullest bar to the barest; the first that fits wins.
  const levels = [
    { resets: true, tokens: true, branch: true, session: true, hint: "long", cells: 10 },
    { resets: true, tokens: true, branch: true, session: true, hint: "short", cells: 10 },
    { resets: false, tokens: true, branch: true, session: true, hint: "short", cells: 8 },
    { resets: false, tokens: false, branch: true, session: true, hint: "short", cells: 8 },
    { resets: false, tokens: false, branch: false, session: true, hint: "short", cells: 6 },
    { resets: false, tokens: false, branch: false, session: false, hint: "short", cells: 6 },
    // An idle sync icon says nothing: it goes before the ^k hint does.
    { resets: false, tokens: false, branch: false, session: false, hint: "short", cells: 6, quiet: true },
    { resets: false, tokens: false, branch: false, session: false, hint: "none", cells: 4, quiet: true },
  ];
  let left: Seg[] = [];
  let right: Seg[] = [];
  for (const l of levels) {
    left = [{ text: " " }, ...join([pill, model, ctx(l.cells), l.tokens ? tokens : [], usage(l.resets, l.session)]), { text: " " }];
    const hint: Seg[] =
      l.hint === "none" ? [] : [{ text: "^k", fg: t.text, bold: true, action: "palette" }, ...(l.hint === "long" ? [{ text: " commands", fg: t.dim, action: "palette" }] : [])];
    const syncShown = "quiet" in l && app.sync === "idle" && !tab.busy ? [] : sync;
    right = [...join([l.branch ? branch : [], syncShown, hint]), { text: " " }];
    if (segsWidth(left) + segsWidth(right) + 1 <= cols) break;
  }
  return { segs: spread(left, right, cols, bg), bg };
}

/** What the status bar shows for DeepSeek, which bills per token instead of a plan. */
export interface DeepseekView {
  balance?: number;
  peak: boolean;
  /** When peak (or off-peak) ends. */
  until: Date;
}

/** "balance $1.97 · conversation $0.004 · peak 2× until 07:00" */
function deepseekSegs(d: DeepseekView, cost: number, t: Theme): Seg[] {
  const balColor = d.balance === undefined ? t.dim : d.balance < 0.5 ? t.red : d.balance < 1 ? t.yellow : t.green;
  const soon = d.until.getTime() - Date.now() < 20 * 60 * 60_000;
  const when = d.until.toLocaleString("en-US", soon ? { hour: "2-digit", minute: "2-digit" } : { weekday: "short", hour: "2-digit", minute: "2-digit" });
  return [
    { text: `${I.gauge} balance `, fg: t.dim, action: "usage" },
    { text: d.balance === undefined ? "—" : `$${d.balance.toFixed(2)}`, fg: balColor, action: "usage" },
    { text: " · conversation ", fg: t.dim, action: "usage" },
    { text: usd(cost), fg: t.text, action: "usage" },
    { text: " · ", fg: t.dim, action: "usage" },
    d.peak
      ? { text: `peak 2× until ${when}`, fg: t.yellow, bold: true, action: "usage" }
      : { text: `off-peak until ${when}`, fg: t.green, action: "usage" },
  ];
}

/** "session ━━━ 33% ↻4h   week ━━━ 54% ↻thu"; dim when the numbers are over an hour old. */
function limitSegs(l: PlanLimits | undefined, t: Theme, o: { resets: boolean; session: boolean; now: number }): Seg[] {
  if (!l || (l.session === undefined && l.week === undefined)) return [{ text: `${I.gauge} plan —`, fg: t.dim, action: "usage" }];
  const stale = o.now - l.at > 60 * 60_000;
  const nowS = o.now / 1000;
  const part = (label: string, v: number | undefined, resets: number | undefined): Seg[] => {
    if (v === undefined) return [];
    // A window whose reset already passed starts again from zero.
    const live = resets && resets < nowS ? 0 : v;
    const color = stale ? t.dim : live >= 0.85 ? t.red : live >= 0.6 ? t.yellow : t.green;
    const cells = 6;
    const filled = Math.round(Math.min(1, live) * cells);
    const segs: Seg[] = [
      { text: `${label} `, fg: t.dim, action: "usage" },
      { text: "━".repeat(filled), fg: color, action: "usage" },
      { text: "━".repeat(cells - filled), fg: t.line, action: "usage" },
      { text: ` ${Math.round(live * 100)}%`, fg: color, action: "usage" },
    ];
    if (o.resets && resets && resets > nowS) segs.push({ text: ` ${I.reset} ${resetsIn(resets, o.now)}`, fg: t.dim, action: "usage" });
    return segs;
  };
  const session = o.session ? part("session", l.session, l.sessionResets) : [];
  const week = part("week", l.week, l.weekResets);
  return [...session, ...(session.length && week.length ? [{ text: "   " }] : []), ...week];
}

/** Puts `left` at the start and `right` at the end, dropping `right` if it does not fit. */
function spread(left: Seg[], right: Seg[], cols: number, bg: string): Seg[] {
  const lw = segsWidth(left);
  const rw = segsWidth(right);
  if (lw + rw + 1 > cols) return fit(left, cols, bg);
  return [...left, { text: " ".repeat(cols - lw - rw) }, ...right];
}

/** The quote sitting above the input: who wrote the message, a one-line excerpt, and a way to drop it. */
export function replyBar(reply: ReplyRef, cols: number, t: Theme): Row[] {
  const bg = t.toolBg;
  const right: Seg[] = [{ text: ` ${I.close} `, fg: t.red, bg, action: "unreply" }];
  const left: Seg[] = [
    { text: ` ${I.reply} `, fg: t.bg, bg: t.accent, bold: true },
    { text: ` replying to ${reply.author}`, fg: t.text, bg },
  ];
  const gap = cols - segsWidth(left) - segsWidth(right);
  const head = gap >= 1 ? [...left, { text: " ".repeat(gap), bg }, ...right] : fit([...left, ...right], cols, bg);
  const excerpt: Seg[] = [
    { text: " ▎ ", fg: t.accent, bg },
    { text: reply.excerpt, fg: t.dim, bg },
  ];
  return [
    { segs: head, bg },
    { segs: fit(excerpt, cols, bg), bg },
  ];
}

/** Above the input while a sent prompt is being edited: says what sending will do, and a way out. */
export function editBar(cols: number, t: Theme): Row[] {
  const bg = t.toolBg;
  const cancel: Seg[] = [{ text: ` ${I.close} cancel `, fg: t.red, bg, action: "unedit" }];
  const icon: Seg = { text: ` ${I.edit} `, fg: t.bg, bg: t.yellow, bold: true };
  // Wrapped, not cut: the warning about what gets replaced must be read whole.
  const textW = Math.max(8, cols - segsWidth([icon]) - segsWidth(cancel) - 1);
  const lines = wrapSegs([{ text: "editing a sent message: it and what followed will be replaced; changed files stay", fg: t.text, bg }], textW);
  return lines.map((line, i) => {
    const left: Seg[] = [i ? { text: " ".repeat(segsWidth([icon])), bg } : icon, { text: " ", bg }, ...line];
    const right = i ? [] : cancel;
    return { segs: fit([...fit(left, cols - segsWidth(right), bg), ...right], cols, bg), bg };
  });
}

// ------------------------------------------------------------- input

export interface InputView {
  editor: Editor;
  focused: boolean;
  title?: string;
  placeholder?: string;
  hint: Seg[];
  maxLines: number;
  /** Pinned on the right of the top border. The context switch lives there. */
  corner?: Seg[];
  /** Border color. The aside mode paints the box so the switch is obvious. */
  border?: string;
}

/** The right-corner switch: "context" keeps the message, "aside" is a side question. */
export function contextCorner(aside: boolean, t: Theme): Seg[] {
  if (aside) return [{ text: " aside ", fg: t.bg, bg: t.yellow, bold: true, action: "aside:toggle" }];
  return [{ text: " context ", fg: t.text, action: "aside:toggle" }];
}

/** The rounded input box: border, text with cursor, hint line. */
export function inputRows(v: InputView, cols: number, t: Theme): Row[] {
  // No fill inside the border: the line sits mid-cell, so a cell background would spill past it.
  const bg = undefined;
  const border = v.border ?? (v.focused ? t.accent : t.line);
  const inner = cols - 4;
  const textCols = inner - 2;

  // Hard-wrap each logical line, remembering where the cursor lands.
  const visual: { segs: Seg[]; first: boolean }[] = [];
  let cursorRow = 0;
  let offset = 0;
  const lines = v.editor.value.split("\n");
  lines.forEach((line, li) => {
    const parts: string[] = [];
    let cur = "";
    let curW = 0;
    for (const g of graphemes(line)) {
      const gw = width(g);
      if (curW + gw > textCols - 1) {
        parts.push(cur);
        cur = "";
        curW = 0;
      }
      cur += g;
      curW += gw;
    }
    parts.push(cur);
    let pos = offset;
    parts.forEach((part, pi) => {
      const start = pos;
      const endPos = pos + part.length;
      const isLastPart = pi === parts.length - 1;
      const hasCursor =
        v.focused && v.editor.cursor >= start && (v.editor.cursor < endPos || (isLastPart && v.editor.cursor === endPos));
      const segs: Seg[] = [];
      if (hasCursor) {
        const at = v.editor.cursor - start;
        const before = part.slice(0, at);
        const ch = graphemes(part.slice(at))[0];
        const after = ch ? part.slice(at + ch.length) : "";
        segs.push({ text: before, fg: t.text });
        if (ch) segs.push({ text: ch, fg: t.bg, bg: t.accent });
        else segs.push({ text: "▌", fg: t.accent });
        segs.push({ text: after, fg: t.text });
        cursorRow = visual.length;
      } else {
        segs.push({ text: part, fg: t.text });
      }
      visual.push({ segs, first: li === 0 && pi === 0 });
      pos = endPos;
    });
    offset += line.length + 1;
  });

  if (!v.editor.value && v.placeholder) {
    visual[0] = {
      segs: [...(v.focused ? [{ text: "▌", fg: t.accent }] : []), { text: v.placeholder, fg: t.dim }],
      first: true,
    };
  }

  const start = Math.max(0, Math.min(cursorRow - v.maxLines + 1, visual.length - v.maxLines));
  const shown = visual.slice(start, start + v.maxLines);

  const titleSegs: Seg[] = v.title ? [{ text: ` ${v.title} `, fg: t.yellow, bold: true }] : [];
  const top = "╭─";
  const rows: Row[] = [];
  const titleW = segsWidth(titleSegs);
  const corner = v.corner ?? [];
  const cornerW = segsWidth(corner);
  const room = cols - 3 - titleW;
  const usedCorner = cornerW > 0 && cornerW < room ? corner : [];
  rows.push({
    segs: [
      { text: top, fg: border },
      ...titleSegs,
      { text: "─".repeat(Math.max(0, room - segsWidth(usedCorner))), fg: border },
      ...usedCorner,
      { text: "╮", fg: border },
    ],
  });
  const boxed = (segs: Seg[]): Row => ({
    segs: [{ text: "│ ", fg: border }, ...fit(segs, inner, bg), { text: " │", fg: border }],
    action: "focus:input",
  });
  shown.forEach((line, i) => {
    const prefix: Seg = line.first && start + i === 0 ? { text: "❯ ", fg: t.accent } : { text: "  " };
    rows.push(boxed([prefix, ...line.segs]));
  });
  rows.push(boxed(v.hint));
  rows.push({ segs: [{ text: "╰" + "─".repeat(Math.max(0, cols - 2)) + "╯", fg: border }] });
  return rows;
}

export function hint(t: Theme, items: [string, string][]): Seg[] {
  return items.flatMap(([k, label]) => [
    { text: k, fg: t.accent },
    { text: ` ${label}   `, fg: t.dim },
  ]);
}

// ------------------------------------------------------------- overlays

export interface ListItem {
  label: string;
  detail?: string;
}

/** A centered rounded box, used by the palette, prompts and help. */
export function boxRows(title: string, body: Row[], cols: number, t: Theme, boxW = Math.min(72, cols - 4)): Row[] {
  const inner = boxW - 4;
  const left = Math.max(0, Math.floor((cols - boxW) / 2));
  const pad: Seg = { text: " ".repeat(left) };
  const titleSeg: Seg[] = [{ text: ` ${title} `, fg: t.accent, bold: true }];
  const tw = segsWidth(titleSeg);
  return [
    { segs: [pad, { text: "╭─", fg: t.accent }, ...titleSeg, { text: "─".repeat(Math.max(0, boxW - 3 - tw)) + "╮", fg: t.accent }] },
    ...body.map((r) => ({
      action: r.action,
      segs: [pad, { text: "│ ", fg: t.accent }, ...fit(r.segs.map((s) => ({ ...s, bg: s.bg ?? r.bg })), inner, r.bg), { text: " │", fg: t.accent }],
    })),
    { segs: [pad, { text: "╰" + "─".repeat(boxW - 2) + "╯", fg: t.accent }] },
  ];
}

export function listRows(items: ListItem[], index: number, inner: number, t: Theme, max = 12, prefix = "item"): Row[] {
  const start = Math.max(0, Math.min(index - max + 1, items.length - max));
  return items.slice(start, start + max).map((item, i) => {
    const sel = start + i === index;
    const bg = sel ? t.selected : undefined;
    const detail: Seg[] = item.detail ? [{ text: item.detail, fg: t.dim }] : [];
    const label: Seg[] = [{ text: sel ? "▸ " : "  ", fg: t.accent }, { text: item.label, fg: sel ? t.white : t.text }];
    const gap = Math.max(1, inner - segsWidth(label) - segsWidth(detail));
    return { segs: [...label, { text: " ".repeat(gap) }, ...detail], bg, action: `${prefix}:${start + i}` };
  });
}

export function paragraph(text: string, inner: number, fg: string): Row[] {
  return wrapSegs([{ text, fg }], inner).map((segs) => ({ segs }));
}
