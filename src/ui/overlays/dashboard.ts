/** The ctrl+d panel: today's usage per backend and what the routing saved (lib/dashboard.ts). */
import type { Dashboard, DashboardLine } from "../../lib/dashboard.js";
import type { DelegationSummary } from "../../lib/delegations.js";
import { type Row, type Seg, blankRow, segsWidth } from "../../text/segments.js";
import type { Theme } from "../../theme.js";
import { boxRows, paragraph } from "../chrome.js";
import { type OverlayContext } from "./context.js";
import { compact, money, pad2 } from "../../lib/format.js";

const pct = (v: number | null) => (v === null ? "–" : `${Math.round(v * 100)}%`);
const cell = (s: string, w: number, right = true) => (right ? s.padStart(w) : s.padEnd(w));

/** ▍SECTION  note */
const section = (title: string, t: Theme, note = ""): Row => ({
  segs: [{ text: "▍", fg: t.accent }, { text: title, fg: t.white, bold: true }, ...(note ? [{ text: `  ${note}`, fg: t.dim }] : [])],
});

/** ━━━━━━──── as segments; `w` cells. */
const bar = (k: number, w: number, color: string, t: Theme): Seg[] => {
  const full = Math.min(w, Math.round(Math.max(0, k) * w));
  return [
    { text: "━".repeat(full), fg: color },
    { text: "━".repeat(w - full), fg: t.line },
  ];
};

/** Three big numbers side by side: label, value, caption. */
function tiles(items: { label: string; value: string; color: string; caption: string }[], inner: number, t: Theme): Row[] {
  const w = Math.floor((inner - 2) / items.length);
  const line = (pick: (i: (typeof items)[number]) => Seg): Row => ({
    segs: [{ text: "  " }, ...items.map((i) => {
      const s = pick(i);
      return { ...s, text: cell(s.text, w, false) };
    })],
  });
  return [
    line((i) => ({ text: i.label, fg: t.dim })),
    line((i) => ({ text: i.value, fg: i.color, bold: true })),
    line((i) => ({ text: i.caption, fg: t.dim })),
  ];
}

function backendRows(lines: DashboardLine[], inner: number, t: Theme, freeReset: string): Row[] {
  const total = lines.reduce((n, l) => n + l.tokens, 0);
  // Base widths; whatever the box has left is shared out, half to the share bar and
  // half to the number columns, so the table spans the box instead of leaving a hole.
  const cols = { label: 17, calls: 9, tokens: 8, share: 14, paid: 8, api: 10 };
  const extra = Math.max(0, inner - 2 - Object.values(cols).reduce((a, b) => a + b, 0));
  const each = Math.floor(extra / 2 / 4);
  cols.calls += each;
  cols.tokens += each;
  cols.paid += each;
  cols.api += each;
  cols.share += extra - each * 4;
  // "  " + bar + " 100%" fills the share column.
  const shareBar = cols.share - 7;
  const rows: Row[] = [
    {
      segs: [
        { text: "  " },
        { text: cell("backend", cols.label, false), fg: t.dim },
        { text: cell("requests", cols.calls), fg: t.dim },
        { text: cell("tokens", cols.tokens), fg: t.dim },
        { text: cell("share", cols.share), fg: t.dim },
        { text: cell("paid", cols.paid), fg: t.dim },
        { text: cell("as API", cols.api), fg: t.dim },
      ],
    },
  ];
  for (const l of lines) {
    // Backends with no traffic today stay in the table, but quiet.
    const active = l.calls > 0 || l.tokens > 0;
    const share = total ? l.tokens / total : 0;
    rows.push({
      segs: [
        { text: active ? "● " : "○ ", fg: active ? t.green : t.line },
        { text: cell(l.label, cols.label, false), fg: active ? t.white : t.dim, bold: active },
        { text: cell(String(l.calls), cols.calls), fg: active ? t.text : t.dim },
        { text: cell(compact(l.tokens), cols.tokens), fg: active ? t.text : t.dim },
        { text: "  " },
        ...(active ? bar(share, shareBar, t.accent, t) : [{ text: " ".repeat(shareBar) }]),
        { text: cell(active ? `${Math.round(share * 100)}%` : "–", 5), fg: t.dim },
        { text: cell(l.paid === null ? "plan" : money(l.paid), cols.paid), fg: l.paid ? t.yellow : t.dim },
        { text: cell(money(l.claudeEquiv), cols.api), fg: active ? t.text : t.dim },
      ],
    });
    if (l.quota) {
      // Lined up with the table: the bar ends where the share column ends, the reset sits under paid/as API.
      const k = l.quota.used / l.quota.limit;
      const color = k >= 0.8 ? t.red : k >= 0.6 ? t.yellow : t.green;
      const count = ` ${l.quota.used}/${l.quota.limit}`;
      const lead = "    quota ";
      const barW = Math.max(6, 2 + cols.label + cols.calls + cols.tokens + cols.share - lead.length - count.length);
      rows.push({
        segs: [
          { text: lead, fg: t.dim },
          ...bar(k, barW, color, t),
          { text: count, fg: l.quota.used ? t.text : t.dim },
          { text: cell(`resets ${freeReset}`, cols.paid + cols.api), fg: t.dim },
        ],
      });
    }
  }
  return rows;
}

function delegationRows(d: { today: DelegationSummary; last30Days: DelegationSummary }, t: Theme): Row[] {
  // Nothing in 30 days: one line, not an empty table.
  if (!d.today.total && !d.last30Days.total) return [{ segs: [{ text: "  no delegations in the last 30 days", fg: t.dim }] }];
  const dcols = [12, 8, 10, 11, 10, 10, 9, 12] as const;
  const dhead = ["", "patches", "applied", "discarded", "hit rate", "tests ok", "cost", "per apply"];
  const rows: Row[] = [{ segs: dhead.map((h, i) => ({ text: cell(h, dcols[i], i > 0), fg: t.dim })) }];
  for (const [label, s] of [["  today", d.today], ["  30 days", d.last30Days]] as const) {
    if (!s.total) {
      rows.push({ segs: [{ text: cell(label, dcols[0], false), fg: t.dim }, { text: "no delegations", fg: t.dim }] });
      continue;
    }
    rows.push({
      segs: [
        { text: cell(label, dcols[0], false), fg: t.text },
        { text: cell(String(s.patches), dcols[1]), fg: t.white },
        { text: cell(String(s.applied), dcols[2]), fg: s.applied ? t.green : t.white },
        { text: cell(String(s.discarded), dcols[3]), fg: s.discarded ? t.red : t.white },
        { text: cell(pct(s.hitRate), dcols[4]), fg: s.hitRate === null ? t.dim : s.hitRate >= 0.7 ? t.green : s.hitRate >= 0.4 ? t.yellow : t.red },
        { text: cell(`${s.testPassed}/${s.patches}`, dcols[5]), fg: s.testPassed === s.patches ? t.green : t.yellow },
        { text: cell(money(s.cost), dcols[6]), fg: t.yellow },
        { text: cell(s.costPerApplied === null ? "–" : money(s.costPerApplied), dcols[7]), fg: t.dim },
      ],
    });
    const unproven = s.applied - s.appliedWithProof;
    const warnings = [s.pending ? `${s.pending} waiting` : "", unproven ? `${unproven} applied without proof` : "", s.empty ? `${s.empty} with no change` : "", s.failed ? `${s.failed} didn't finish` : ""].filter(Boolean);
    if (warnings.length) rows.push({ segs: [{ text: " ".repeat(dcols[0]) + "⚠ " + warnings.join(" · "), fg: t.yellow }] });
  }
  for (const n of d.last30Days.byLevel) {
    rows.push({
      segs: [
        { text: cell(`  ${n.level} 30d`, dcols[0], false), fg: t.dim },
        { text: cell(String(n.patches), dcols[1]), fg: t.dim },
        { text: cell(String(n.applied), dcols[2]), fg: t.dim },
        { text: " ".repeat(dcols[3] + dcols[4] + dcols[5]) },
        { text: cell(money(n.cost), dcols[6]), fg: t.dim },
      ],
    });
  }
  return rows;
}

export function dashboardRows(p: Dashboard, ctx: OverlayContext): Row[] {
  const { t, chatOuterW } = ctx;
  const boxW = Math.min(96, chatOuterW - 4);
  const inner = boxW - 4;
  const apiTotal = p.lines.reduce((n, l) => n + l.claudeEquiv, 0);
  const [y, m, d] = p.day.split("-").map(Number);
  const weekday = new Date(y!, m! - 1, d!).toLocaleString("en-US", { weekday: "short" });
  const rule: Row = { segs: [{ text: "─".repeat(inner), fg: t.line }] };
  const closes: Seg[] = [{ text: "any key closes", fg: t.dim }];

  const body: Row[] = [
    blankRow(),
    ...tiles(
      [
        { label: "PAID TODAY", value: money(p.paidUsd), color: p.paidUsd ? t.yellow : t.white, caption: "real spend" },
        { label: "SAVED", value: money(p.savedUsd), color: p.savedUsd ? t.green : t.white, caption: "DeepSeek + free at Opus" },
        { label: "IF IT WERE API", value: money(apiTotal), color: t.text, caption: "same tokens on Claude" },
      ],
      inner,
      t,
    ),
    blankRow(),
    rule,
    section("BACKENDS", t),
    ...backendRows(p.lines, inner, t, p.freeReset),
    blankRow(),
    rule,
    section("CODE DELEGATION", t, "DeepSeek patches"),
    ...delegationRows(p.delegations, t),
    blankRow(),
    rule,
    ...paragraph(`"as API": the same tokens priced on Claude (Opus 5.5; Sonnet/Haiku when that was the model). This computer only.`, inner, t.dim),
    { segs: [{ text: " ".repeat(Math.max(0, inner - segsWidth(closes))) }, ...closes] },
  ];
  return boxRows(`usage today · ${weekday} ${pad2(d)}/${pad2(m)}`, body, chatOuterW, t, boxW);
}
