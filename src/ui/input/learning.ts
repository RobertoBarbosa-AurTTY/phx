/**
 * The learning panel (overlays/learning.ts): opening it, its keys and clicks, and measuring from
 * inside it. Also /learning mark <text>.
 */
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { BUNFIG } from "../../lib/bunMcp.js";
import { benchFile, eventsFile, readLearning, summarizeLearning, TASK_TYPES, type LearningData } from "../../lib/learning.js";
import type { Ctl } from "../app/controller.js";
import type { InkKey } from "../app/types.js";
import { type Learning, type Panel, PANELS, shownBooks, shownModels, shownWeeks } from "../overlays/learning.js";
import { openReader } from "./reader.js";
import { appendJsonl, readJsonl } from "../../lib/jsonl.js";

const BENCH = fileURLToPath(new URL("../../bench/run.ts", import.meta.url));
/** The measurement in progress outlives the panel: closing and reopening it shows it again. */
let running: string | undefined;

/** The panel on its last week, on the book the search does worst. */
export function learningOverlay(data: LearningData, model?: string): Learning {
  const summary = summarizeLearning(data, model);
  const books = shownBooks(summary);
  const worst = books.reduce((at, b, i) => ((b.rate ?? 2) < (books[at]?.rate ?? 2) ? i : at), 0);
  return { kind: "learning", data, summary, panel: "curve", week: Math.max(0, shownWeeks(summary).length - 1), model: 0, type: 0, book: worst, dot: 0, bench: running };
}

export function learningCommand(ctl: Ctl, arg: string): void {
  const { notice } = ctl.core;
  const mark = /^mark(?:\s+(.*))?$/s.exec(arg);
  if (mark) {
    const text = mark[1]?.replace(/\s+/g, " ").trim();
    if (!text) return notice("use: /learning mark <what changed> (e.g. /learning mark new book on RAG)", "error");
    appendJsonl(eventsFile(), { at: new Date().toISOString(), text });
    return notice(`marked on the learning curve: ${text}`);
  }
  if (arg && !/^[\w.:-]+$/.test(arg)) return notice("use: /learning, /learning <model> or /learning mark <what changed>", "error");
  const o = learningOverlay(readLearning(), arg || undefined);
  if (arg && o.summary.model !== arg) return notice(`${arg} was not measured yet · measured: ${o.summary.models.join(", ") || "none"}`, "error");
  ctl.view.setOverlay(o);
}

const clamp = (n: number, length: number) => Math.max(0, Math.min(length - 1, n));

/** The panel after a key, or undefined when the key does nothing here. Pure: tests press keys directly. */
export function moveLearning(o: Learning, input: string, key: Partial<InkKey>): Learning | undefined {
  const s = o.summary;
  if (key.tab) return { ...o, panel: PANELS[(PANELS.indexOf(o.panel) + (key.shift ? PANELS.length - 1 : 1)) % PANELS.length]! };
  if (/^[1-3]$/.test(input)) return { ...o, panel: PANELS[Number(input) - 1]! };
  const x = key.rightArrow || input === "l" ? 1 : key.leftArrow || input === "h" ? -1 : 0;
  const y = key.downArrow || input === "j" ? 1 : key.upArrow || input === "k" ? -1 : 0;
  if (o.panel === "curve") {
    if (x) return { ...o, week: clamp(o.week + x, shownWeeks(s).length) };
    if (input === "m" && s.models.length > 1) {
      const model = s.models[(s.models.indexOf(s.model!) + 1) % s.models.length]!;
      const summary = summarizeLearning(o.data, model);
      return { ...o, summary, week: Math.max(0, shownWeeks(summary).length - 1) };
    }
    return undefined;
  }
  if (o.panel === "models") return x || y ? { ...o, type: clamp(o.type + x, TASK_TYPES.length), model: clamp(o.model + y, shownModels(s).length) } : undefined;
  const books = shownBooks(s);
  if (y) return { ...o, book: clamp(o.book + y, books.length), dot: 0 };
  if (x) return { ...o, dot: clamp(o.dot + x, books[o.book]?.sections.length ?? 1) };
  if (input === "n") {
    // The next stretch the search misses, going on through the other books and around.
    const missed = books.flatMap((b, book) => b.levels.flatMap((l, dot) => (l === "bad" || l === "mid" ? [{ book, dot }] : [])));
    const next = missed.find((m) => m.book > o.book || (m.book === o.book && m.dot > o.dot)) ?? missed[0];
    return next && { ...o, ...next };
  }
  return undefined;
}

function openDot(ctl: Ctl, o: Learning): void {
  const book = shownBooks(o.summary)[o.book];
  const section = book?.sections[o.dot];
  if (book && section) openReader(ctl, book.slug, section.from);
}

export function learningKeys(ctl: Ctl, o: Learning, input: string, key: InkKey): void {
  const { setOverlay } = ctl.view;
  if (input === "r") return measure(ctl, o);
  if (o.confirm) return setOverlay({ ...o, confirm: false });
  if (key.return && o.panel === "map") return openDot(ctl, o);
  const next = moveLearning(o, input, key);
  if (next) setOverlay(next);
}

/** Clicks: `learn<what>:<args>`. A click on the selected dot opens its page. */
export function learningClick(ctl: Ctl, o: Learning, what: string, rest: string): void {
  const { setOverlay } = ctl.view;
  const [a = 0, b = 0] = rest.split(":").map(Number);
  if (what === "learnbench") return measure(ctl, o);
  if (what === "learnpanel") return setOverlay({ ...o, panel: rest as Panel, confirm: false });
  if (what === "learnweek") return setOverlay({ ...o, panel: "curve", week: a });
  if (what === "learncell") return setOverlay({ ...o, panel: "models", model: a, type: b });
  if (what === "learnbook") return setOverlay({ ...o, panel: "map", book: a, dot: 0 });
  if (what === "learndot") {
    if (o.panel === "map" && o.book === a && o.dot === b) return openDot(ctl, o);
    return setOverlay({ ...o, panel: "map", book: a, dot: b });
  }
}

/** Runs the fixed tasks on Sonnet in the background. It spends the plan, so it asks first. */
function measure(ctl: Ctl, o: Learning): void {
  if (running) return;
  if (!o.confirm) return ctl.view.setOverlay({ ...o, confirm: true });
  const show = (text: string | undefined) => {
    running = text;
    // Only the measurements changed: the map is kept, since reading it takes a moment.
    ctl.view.setOverlay((cur) => {
      if (cur?.kind !== "learning") return cur;
      const data = { ...cur.data, bench: readJsonl<LearningData["bench"][number]>(benchFile()) };
      const summary = summarizeLearning(data, cur.summary.model);
      return { ...cur, data, summary, bench: text, confirm: false, week: text ? cur.week : Math.max(0, shownWeeks(summary).length - 1) };
    });
  };
  show("começando…");
  const p = spawn(process.execPath, [`--config=${BUNFIG}`, "run", BENCH, "--models", "sonnet", "--reps", "5"], { stdio: ["ignore", "pipe", "pipe"] });
  const stop = () => p.kill();
  process.once("exit", stop);
  let last = "";
  let error = "";
  p.stdout.on("data", (d: Buffer) => {
    const lines = d.toString().split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("See it"));
    if (!lines.length) return;
    last = lines.at(-1)!;
    show(last);
  });
  p.stderr.on("data", (d: Buffer) => (error = (error + d).slice(-300)));
  p.on("error", (e) => (error = e.message));
  p.on("close", (code) => {
    process.off("exit", stop);
    show(undefined);
    ctl.core.notice(code === 0 ? `measurement done: ${last} · /learning` : `measurement with failures: ${error.trim() || last}`, code === 0 ? "info" : "error");
  });
}
