/** The agent picker: the default style first, then each agent .md file, and a detail card for the one selected. */
import { I } from "../icons.js";
import type { Agent } from "../../lib/agents.js";
import { tildePath } from "../../lib/system.js";
import { type Row, type Seg, blankRow, fit, segsWidth, wrapSegs } from "../../text/segments.js";
import type { Theme } from "../../theme.js";
import { boxRows } from "../chrome.js";
import type { OverlayContext } from "./context.js";

const EFFORT_ICON: Record<string, string> = { low: "◔", medium: "◑", high: "◕", xhigh: "●", max: "●" };
const effortColor = (e: string | undefined, t: Theme) => (!e ? t.dim : e === "low" ? t.green : e === "medium" ? t.yellow : t.accent);

/** What the default (no file) looks like next to the real agents. */
const DEFAULT = { name: "Default", description: "Phoenix A's concise and economical style", effort: undefined, model: undefined, project: false };

export function agentsRows(index: number, ctx: OverlayContext): Row[] {
  const { t, agents, activeAgentId, chatH, chatOuterW } = ctx;
  const boxW = Math.min(96, chatOuterW - 4);
  const inner = boxW - 4;
  const rows: (Pick<Agent, "name" | "description" | "effort" | "model" | "project"> & { id?: string })[] = [DEFAULT, ...agents];
  const nameW = Math.min(20, Math.max(8, ...rows.map((a) => a.name.length)) + 2);
  const effortW = 10;
  const tagW = 9;
  const descW = Math.max(10, inner - 4 - nameW - effortW - tagW);

  // The list: marker, name, description (cut), effort, where it comes from.
  const max = Math.max(3, chatH - 22);
  const start = Math.max(0, Math.min(index - max + 1, rows.length - max));
  const list: Row[] = rows.slice(start, start + max).map((a, k) => {
    const i = start + k;
    const sel = i === index;
    const active = (a.id ?? undefined) === activeAgentId || (!a.id && !activeAgentId);
    const bg = sel ? t.selected : undefined;
    const effort = a.effort ? `${EFFORT_ICON[a.effort] ?? "◑"} ${a.effort}` : "—";
    return {
      segs: [
        { text: sel ? "▸ " : "  ", fg: t.accent },
        { text: active ? "● " : "  ", fg: t.green },
        { text: a.name.padEnd(nameW).slice(0, nameW), fg: sel || active ? t.white : t.text, bold: sel || active },
        ...fit([{ text: a.description, fg: t.dim }], descW - 1, bg),
        { text: " " },
        { text: effort.padEnd(effortW), fg: effortColor(a.effort, t) },
        { text: (a.id ? (a.project ? "project" : "global") : "built-in").padStart(tagW - 1) + " ", fg: a.project ? t.blue : t.dim },
      ],
      bg,
      action: `agentpick:${i}`,
    };
  });
  if (start > 0) list.unshift({ segs: [{ text: `    ↑ ${start} more`, fg: t.dim }] });
  if (start + max < rows.length) list.push({ segs: [{ text: `    ↓ ${rows.length - start - max} more`, fg: t.dim }] });

  // Detail card of the selected one: full description, facts, file, the start of its prompt.
  const sel = index ? agents[index - 1] : undefined;
  const cur = rows[index] ?? DEFAULT;
  const isActive = sel ? sel.id === activeAgentId : !activeAgentId;
  const fact = (label: string, value: Seg[]): Seg[] => [{ text: label, fg: t.dim }, ...value, { text: "    " }];
  const detail: Row[] = [
    {
      segs: [
        { text: "▍", fg: t.accent },
        { text: cur.name, fg: t.white, bold: true },
        ...(isActive ? [{ text: "  ● in use", fg: t.green }] : []),
      ],
    },
    ...wrapSegs([{ text: cur.description, fg: t.text }], inner - 2).map((segs) => ({ segs: [{ text: "  " }, ...segs] })),
    blankRow(),
    {
      segs: [
        { text: "  " },
        ...fact("effort ", [{ text: cur.effort ? `${EFFORT_ICON[cur.effort] ?? "◑"} ${cur.effort}` : "current", fg: effortColor(cur.effort, t) }]),
        ...fact("model ", [{ text: cur.model ?? "current", fg: cur.model ? t.white : t.dim }]),
        ...fact("scope ", [{ text: sel ? (sel.project ? "this project" : "every project") : "built-in", fg: sel?.project ? t.blue : t.text }]),
      ],
    },
  ];
  if (sel) {
    detail.push({ segs: [{ text: "  file   ", fg: t.dim }, { text: tildePath(sel.path), fg: t.text }] });
    const preview = sel.prompt
      .split("\n")
      .map((l) => l.trim())
      .filter(Boolean)
      .slice(0, 3);
    if (preview.length) {
      detail.push(blankRow());
      for (const l of preview) detail.push({ segs: [{ text: "  │ ", fg: t.line }, ...fit([{ text: l, fg: t.dim }], inner - 4)] });
    }
  } else {
    detail.push({ segs: [{ text: "  no file: ", fg: t.dim }, { text: "n", fg: t.white, bold: true }, { text: " creates an agent of your own", fg: t.dim }] });
  }

  const key = (k: string, label: string, color: string, action: string): Seg[] => [
    { text: ` ${k} `, fg: t.bg, bg: color, bold: true, action },
    { text: ` ${label}`, fg: t.text, action },
    { text: "    " },
  ];
  const buttons: Seg[] = [
    ...key("⏎", "use", t.green, `agentpick:${index}`),
    ...(sel ? key("e", "edit .md", t.yellow, `agentedit:${index}`) : []),
    ...key("n", "new", t.blue, "agentnew"),
  ];
  const hint: Seg[] = [{ text: "↑↓ choose · esc close", fg: t.dim }];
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
  return boxRows(`${I.agent} agents`, body, chatOuterW, t, boxW);
}
