/**
 * The model picker: one row per model in columns (marker, name, what it is, what it costs), a header
 * per backend with its state (ready or no key), a detail card of the selected model and key buttons.
 */
import { freeDailyLimit } from "../../lib/freeQuota.js";
import "../../providers/sandbase.js"; // registers the key count behind freeDailyLimit
import { ECONOMY_AT } from "../../providers/orchestrator.js";
import { MODEL_CHOICES, type ModelChoice, unavailable } from "../../providers/models.js";
import { type Row, type Seg, blankRow, fit, segsWidth, wrapSegs } from "../../text/segments.js";
import type { Theme } from "../../theme.js";
import { boxRows } from "../chrome.js";
import { I } from "../icons.js";
import type { OverlayContext } from "./context.js";

const groupColor = (g: ModelChoice["group"], t: Theme) => (g === "Claude" ? t.accent : g === "Grok" ? t.white : g === "DeepSeek" ? t.blue : t.green);
const COST: Record<ModelChoice["group"], string> = { Claude: "plan", Grok: "grok plan", DeepSeek: "$ paid", Free: "free" };
const GROUP_NOTE: Record<ModelChoice["group"], string> = {
  Claude: "Claude plan · no extra cost",
  Grok: "Grok plan · its own weekly quota",
  DeepSeek: "DeepSeek API · paid per use",
  Free: "SandBase free keys",
};

/** The longer text of the detail card, and which model actually answers. */
const ABOUT: Record<string, { about: string; runs: string }> = {
  orchestrator: {
    about: "Claude Sonnet. Below 70% of the weekly plan it is plain Claude; from 70% on it hands reading, summaries and extraction to DeepSeek, so the week lasts longer.",
    runs: "Claude Sonnet",
  },
  "orchestrator-opus": { about: "DeepClaude on Opus: architecture and hard tasks. Same 70% economy rule; uses more of the plan per message.", runs: "Claude Opus" },
  sonnet: { about: "Plain Claude Sonnet, never routed to DeepSeek. Good balance for everyday work.", runs: "Claude Sonnet" },
  opus: { about: "Plain Claude Opus, the most capable. Spends the plan fastest.", runs: "Claude Opus" },
  haiku: { about: "Claude Haiku: quick answers and small edits, light on the plan.", runs: "Claude Haiku" },
  grok: { about: "Grok 4.7 through `grok agent` (ACP). Uses the Grok plan, not Claude's; its conversations are its own, so switching from Claude starts a new one.", runs: "Grok 4.7" },
  "grok:grok-4.7-build-fast": { about: "Grok's fast build model: quick edits and questions, lighter on the Grok weekly quota.", runs: "grok-4.7-build-fast" },
  "deepclaude-pro": { about: "DeepSeek V4 Pro running inside Claude Code. Billed by the DeepSeek API per token; does not touch the Claude plan.", runs: "DeepSeek V4 Pro" },
  "deepclaude-flash": { about: "DeepSeek Flash inside Claude Code: cheap and fast, billed per token by the DeepSeek API.", runs: "DeepSeek Flash" },
  free: { about: "DeepSeek V4.1 Flash through SandBase. Key A serves the first 200 requests of the day, then key B (when saved) takes over: 400 in all. No subagents.", runs: "DeepSeek V4.1 Flash" },
};

export function modelsRows(index: number, ctx: OverlayContext): Row[] {
  const { t, chatOuterW, tabModel } = ctx;
  const boxW = Math.min(96, chatOuterW - 4);
  const inner = boxW - 4;
  const known = MODEL_CHOICES.some((m) => m.id === tabModel);
  const nameW = Math.max(...MODEL_CHOICES.map((m) => m.label.length)) + 2;
  const costW = 11;
  const descW = Math.max(10, inner - 4 - nameW - costW);

  // The list, grouped by backend.
  const list: Row[] = [];
  let group = "";
  MODEL_CHOICES.forEach((m, i) => {
    if (m.group !== group) {
      group = m.group;
      const why = unavailable(m.group);
      const color = groupColor(m.group, t);
      const state: Seg[] = why ? [{ text: `✗ ${why}`, fg: t.yellow }] : [{ text: "● ready", fg: t.green }];
      const note = m.group === "Free" ? `${GROUP_NOTE.Free} · ${freeDailyLimit()} requests a day` : GROUP_NOTE[m.group];
      const title: Seg[] = [{ text: " ▌", fg: color }, { text: m.group.toUpperCase(), fg: color, bold: true }, { text: "  " }, { text: note, fg: t.dim }];
      const gap = Math.max(1, inner - segsWidth(title) - segsWidth(state) - 1);
      if (list.length) list.push(blankRow());
      list.push({ segs: [...title, { text: " " + "─".repeat(gap - 1) + " ", fg: t.line }, ...state] });
    }
    const sel = i === index;
    const current = m.id === tabModel;
    const bg = sel ? t.selected : undefined;
    const economyTag = (m.id === "orchestrator" || m.id === "orchestrator-opus") && ctx.economy;
    list.push({
      segs: [
        { text: sel ? " ▸ " : "   ", fg: t.accent, bold: true },
        { text: current ? "● " : "  ", fg: t.green },
        { text: m.label.padEnd(nameW), fg: sel || current ? t.white : t.text, bold: sel || current },
        ...fit([{ text: m.detail, fg: sel ? t.text : t.dim }], descW - 1, bg),
        { text: " " },
        { text: (economyTag ? "economy" : COST[m.group]).padStart(costW - 1), fg: economyTag ? t.green : groupColor(m.group, t) },
      ],
      bg,
      action: `modelpick:${i}`,
    });
  });
  const other = MODEL_CHOICES.length;
  const otherSel = index === other;
  list.push(blankRow());
  list.push({
    segs: [
      { text: otherSel ? " ▸ " : "   ", fg: t.accent, bold: true },
      { text: !known && tabModel ? "● " : "  ", fg: t.green },
      { text: "other…".padEnd(nameW), fg: otherSel ? t.white : t.text, bold: otherSel },
      { text: !known && tabModel ? `in use: ${tabModel}` : "type any model name (e.g. claude-opus-5-5)", fg: t.dim },
    ],
    bg: otherSel ? t.selected : undefined,
    action: `modelpick:${other}`,
  });

  // Detail card of the selected model.
  const m = MODEL_CHOICES[index];
  const fact = (label: string, value: string, fg: string): Seg[] => [{ text: label, fg: t.dim }, { text: value, fg }, { text: "    " }];
  const detail: Row[] = [];
  if (m) {
    const info = ABOUT[m.id] ?? { about: m.detail, runs: m.label };
    const deep = m.id === "orchestrator" || m.id === "orchestrator-opus";
    const week = ctx.week !== undefined ? `${Math.round(ctx.week * 100)}%` : "—";
    detail.push({
      segs: [
        { text: "▍", fg: groupColor(m.group, t) },
        { text: m.label, fg: t.white, bold: true },
        ...(m.id === tabModel ? [{ text: "  ● in use", fg: t.green }] : []),
      ],
    });
    detail.push(...wrapSegs([{ text: info.about, fg: t.text }], inner - 2).map((segs) => ({ segs: [{ text: "  " }, ...segs] })));
    detail.push(blankRow());
    detail.push({
      segs: [
        { text: "  " },
        ...fact("runs ", info.runs, t.white),
        ...fact("cost ", COST[m.group], groupColor(m.group, t)),
        ...(deep
          ? fact("economy ", ctx.economy ? `on · week ${week}` : `off · week ${week} of ${Math.round(ECONOMY_AT * 100)}%`, ctx.economy ? t.green : t.dim)
          : []),
      ],
    });
    const why = unavailable(m.group);
    if (why) detail.push({ segs: [{ text: "  ", fg: t.dim }, { text: `✗ ${why}`, fg: t.yellow }] });
  } else {
    detail.push({ segs: [{ text: "▍", fg: t.accent }, { text: "Other model", fg: t.white, bold: true }] });
    detail.push({ segs: [{ text: "  Any name claude accepts, a DeepSeek id or free:<sandbase model> (e.g. free:z-ai/glm-5.3).", fg: t.text }] });
  }

  const key = (k: string, label: string, color: string, action?: string): Seg[] => [
    { text: ` ${k} `, fg: t.bg, bg: color, bold: true, action },
    { text: ` ${label}`, fg: t.text, action },
    { text: "    " },
  ];
  const buttons: Seg[] = [...key("⏎", "use on this tab", t.green, `modelpick:${index}`)];
  const hint: Seg[] = [{ text: "↑↓ choose · esc close · applies from the next message", fg: t.dim }];
  const gap = Math.max(1, inner - segsWidth(buttons) - segsWidth(hint));

  const body: Row[] = [
    blankRow(),
    ...list,
    blankRow(),
    { segs: [{ text: "─".repeat(inner), fg: t.line }] },
    ...detail,
    blankRow(),
    { segs: [{ text: "─".repeat(inner), fg: t.line }] },
    { segs: [...buttons, { text: " ".repeat(gap) }, ...hint] },
  ];
  return boxRows(`${I.gauge} model for this tab`, body, chatOuterW, t, boxW);
}
