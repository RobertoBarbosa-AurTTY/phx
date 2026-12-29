import type { LogStream } from "../lib/logs.js";
import { I } from "../ui/icons.js";
import { linkify } from "../lib/sourceRefs.js";
import { scoreboard } from "../lib/testRunner.js";
import { type Row, type Seg, fit, segsWidth, wrapSegs } from "../text/segments.js";
import type { Theme } from "../theme.js";

export interface LogsView {
  errorsOnly: boolean;
  selected?: number;
  /** Lines scrolled up from the end; 0 follows the tail. */
  scroll: number;
  focused: boolean;
  /** Line open in the detail view (click on a line); esc goes back to the list. */
  detail?: number;
  /** Lines scrolled down in the detail view. */
  detailScroll?: number;
}

/** A JSON object inside the line, pretty-printed; the text before it stays on the first line. */
function prettyJson(line: string): string[] {
  const at = line.indexOf("{");
  if (at < 0) return [line];
  try {
    const obj = JSON.parse(line.slice(at));
    const head = line.slice(0, at).trimEnd();
    return [...(head ? [head] : []), ...JSON.stringify(obj, null, 2).split("\n")];
  } catch {
    return [line];
  }
}

/** The line at `index` with the lines around it and its stack trace, JSON expanded. */
export function detailLines(stream: LogStream, index: number): string[] {
  return stream.excerpt(index).split("\n").flatMap(prettyJson);
}

function detailRows(stream: LogStream, view: LogsView, index: number, cols: number, height: number, cwd: string, t: Theme): Row[] {
  const line = stream.lines[index]!;
  const color = line.level === "error" ? t.red : line.level === "warn" ? t.yellow : t.text;
  const head: Seg[] = [
    { text: ` ${I.console} detail `, fg: t.accent, bold: true },
    { text: line.level === "stack" ? "stack" : line.level, fg: color, bold: true },
    { text: `  line ${index + 1} of ${stream.lines.length}`, fg: t.dim },
    { text: "  · ↑↓ scroll · esc back", fg: t.dim },
  ];
  const buttons: Seg[] = [
    { text: ` ${I.bug} investigate `, fg: t.bg, bg: t.accent, bold: true, action: "logs:investigate" },
    { text: " " },
    { text: " copy ", fg: t.bg, bg: t.line, bold: true, action: "logs:copy" },
    { text: " " },
    { text: " ← back ", fg: t.text, action: "logs:back" },
  ];
  const gap = Math.max(1, cols - segsWidth(head) - segsWidth(buttons));
  const rows: Row[] = [{ segs: [...head, { text: " ".repeat(gap) }, ...buttons], bg: t.toolBg }];
  const body = detailLines(stream, index).flatMap((text) => wrapSegs(linkify([{ text: text || " ", fg: t.text }], cwd, t.blue), cols - 2));
  const room = Math.max(1, height - 1);
  const start = Math.min(view.detailScroll ?? 0, Math.max(0, body.length - room));
  for (const segs of body.slice(start, start + room)) rows.push({ segs: fit([{ text: "  " }, ...segs], cols, t.codeBg), bg: t.codeBg });
  if (start + room < body.length) rows[rows.length - 1] = { segs: [{ text: `  ↓ ${body.length - start - room} more lines`, fg: t.accent, bold: true }], bg: t.codeBg };
  while (rows.length < height) rows.push({ segs: [{ text: " ".repeat(cols), bg: t.codeBg }], bg: t.codeBg });
  return rows.slice(0, height);
}

/** Lines of a long block shown in the list; the rest is behind "… +N lines" (the detail shows all). */
export const BLOCK_PREVIEW = 3;

/** One printed row of the list: a line of a block, or the "+N lines" of a long one. */
export interface ListRow {
  /** Line index (for "more" rows, the block's first line). */
  line: number;
  /** First line of the block: what a click selects and opens. */
  start: number;
  /** Position of the block among the shown ones (for the zebra background). */
  nth: number;
  level: "error" | "warn" | "info";
  /** Hidden lines of a long block. */
  more?: number;
}

/** The list as printed: blocks (one log entry each), filtered, long ones cut to BLOCK_PREVIEW lines. */
export function listRows(stream: LogStream, errorsOnly: boolean): ListRow[] {
  const out: ListRow[] = [];
  const lines = stream.lines;
  let nth = 0;
  for (let i = 0; i < lines.length; ) {
    let end = i + 1;
    while (end < lines.length && lines[end]!.block === lines[i]!.block) end++;
    const span = lines.slice(i, end);
    const level = span.some((l) => l.level === "error") ? "error" : span.some((l) => l.level === "warn") ? "warn" : "info";
    if (!errorsOnly || level !== "info") {
      const shown = Math.min(end - i, BLOCK_PREVIEW);
      for (let k = 0; k < shown; k++) out.push({ line: i + k, start: i, nth, level });
      if (end - i > shown) out.push({ line: i, start: i, nth, level, more: end - i - shown });
      nth++;
    }
    i = end;
  }
  return out;
}

/** First line of each shown block, in order (for ↑↓). */
export function blockStarts(rows: ListRow[]): number[] {
  return [...new Set(rows.map((r) => r.start))];
}

export function logsRows(stream: LogStream, view: LogsView, cols: number, height: number, cwd: string, t: Theme): Row[] {
  if (view.detail !== undefined && stream.lines[view.detail]) return detailRows(stream, view, view.detail, cols, height, cwd, t);
  const list = listRows(stream, view.errorsOnly);
  const errors = stream.lines.filter((l) => l.level === "error").length;
  const score = stream.tests ? scoreboard(stream.lines.map((l) => l.text)) : undefined;
  const head: Seg[] = [
    { text: ` ${I.console} ${stream.tests ? "tests" : "logs"} `, fg: view.focused ? t.accent : t.white, bold: true },
    ...(stream.tests
      ? score
        ? [{ text: `✓ ${score.pass} `, fg: t.green, bold: true }, { text: `✗ ${score.fail}  `, fg: score.fail ? t.red : t.dim, bold: true }]
        : [{ text: stream.live ? "running…  " : "no scoreboard  ", fg: t.yellow }]
      : []),
    { text: stream.spec, fg: t.text },
    { text: stream.live ? "  ● live" : "  ○ stopped", fg: stream.live ? t.green : t.dim },
    { text: `  ${stream.lines.length} lines`, fg: t.dim },
    ...(errors && !stream.tests ? [{ text: ` · ${I.error} ${errors} errors`, fg: t.red }] : []),
  ];
  const buttons: Seg[] = [
    { text: view.errorsOnly ? ` ${I.filter} errors only ` : ` ${I.filter} errors only `, fg: view.errorsOnly ? t.yellow : t.dim, action: "logs:errors" },
    { text: " " },
    stream.tests
      ? { text: ` ${I.bug} fix `, fg: t.bg, bg: score?.fail ? t.red : t.line, bold: true, action: "logs:fix" }
      : { text: ` ${I.bug} investigate `, fg: t.bg, bg: t.accent, bold: true, action: "logs:investigate" },
    { text: " " },
    { text: ` ${I.trash}`, fg: t.red, action: "logs:clear" }, { text: " clear ", fg: t.dim, action: "logs:clear" },
    { text: ` ${I.close} `, fg: t.red, bold: true, action: "logs:close" },
  ];
  const gap = Math.max(1, cols - segsWidth(head) - segsWidth(buttons));
  const rows: Row[] = [{ segs: [...head, { text: " ".repeat(gap) }, ...buttons], bg: t.toolBg }];

  const room = Math.max(1, height - 1);
  const end = Math.max(0, list.length - view.scroll);
  const slice = list.slice(Math.max(0, end - room), end);
  for (const r of slice) {
    const line = stream.lines[r.line]!;
    const selected = view.selected === r.start;
    // Each block (log entry) on its own background, alternating, with a bar colored by its level.
    const bg = selected ? t.selected : r.nth % 2 ? t.panel : t.codeBg;
    const bar = r.level === "error" ? t.red : r.level === "warn" ? t.yellow : t.line;
    const color = line.level === "error" ? t.red : line.level === "warn" ? t.yellow : line.level === "stack" ? t.text : t.dim;
    const head: Seg = { text: selected ? "▌▶" : "▌ ", fg: selected ? t.accent : bar };
    const segs = r.more
      ? [head, { text: `  … +${r.more} lines · click to see all`, fg: t.dim, italic: true }]
      : linkify([head, { text: line.text || " ", fg: color }], cwd, t.blue);
    rows.push({ segs: fit(segs, cols, bg).map((x) => ({ ...x, bg: x.bg ?? bg })), bg, action: `logs:sel:${r.start}` });
  }
  if (slice.length === 0) {
    rows.push({
      segs: [{ text: view.errorsOnly ? "  no errors or warnings yet" : "  waiting for output…", fg: t.dim, italic: true }],
      bg: t.codeBg,
    });
  }
  while (rows.length < height) rows.push({ segs: [{ text: " ".repeat(cols), bg: t.codeBg }], bg: t.codeBg });
  return rows.slice(0, height);
}
