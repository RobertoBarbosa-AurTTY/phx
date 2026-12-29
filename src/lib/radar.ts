/**
 * Radar: Claude asks Grok, through the `radar` MCP server (src/mcp/radar.ts), what is new on X and
 * the web about a topic. Grok runs headless, read-only, in an empty folder, with no memory; it
 * answers with dated, linked items. They are leads, not facts: whoever uses them checks the link
 * or the official docs first. A daily cap keeps the Grok plan from running out.
 */
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { statePath } from "./paths.js";
import { localDay } from "./format.js";

export interface RadarItem {
  date: string;
  author: string;
  url: string;
  summary: string;
}

export interface RadarResult {
  items: RadarItem[];
  takeaways: string[];
}

export interface RadarQuery {
  topic: string;
  /** How far back to look, in days (1–30). */
  days: number;
  /** What matters most in the answer (e.g. "tools that solve X", "breaking changes"). */
  focus?: string;
}

export const RADAR_SCHEMA = {
  type: "object",
  properties: {
    items: {
      type: "array",
      items: {
        type: "object",
        properties: { date: { type: "string" }, author: { type: "string" }, url: { type: "string" }, summary: { type: "string" } },
        required: ["date", "author", "url", "summary"],
      },
    },
    takeaways: { type: "array", items: { type: "string" } },
  },
  required: ["items", "takeaways"],
};

export const clampDays = (days: unknown): number => {
  const n = Math.round(Number(days));
  return Number.isFinite(n) ? Math.min(30, Math.max(1, n)) : 14;
};

export function radarPrompt(q: RadarQuery): string {
  return [
    `Search X and the web for what is new about: ${q.topic}`,
    `Only the last ${q.days} day(s).`,
    q.focus ? `What matters most: ${q.focus}` : "",
    "Give 3 to 6 items, each with its date (YYYY-MM-DD), author, a direct link to the post or page, and a factual one-paragraph summary.",
    "Prefer primary sources (the author, the project, official docs, release notes) over reposts and opinions.",
    "Never invent a link: leave an item out if you cannot give its real URL.",
    "Then 2 to 4 takeaways: what a software engineer building AI tools should learn or change because of this.",
    "Answer with exactly one JSON object matching the schema, nothing before or after it.",
  ]
    .filter(Boolean)
    .join("\n");
}

/** Grok headless: one turn, read-only (plan mode), no cross-session memory, structured output. */
export function radarArgs(prompt: string): string[] {
  return ["-p", prompt, "--json-schema", JSON.stringify(RADAR_SCHEMA), "--permission-mode", "plan", "--no-memory", "--max-turns", "16", "--output-format", "json"];
}

const isResult = (v: unknown): v is RadarResult =>
  !!v && typeof v === "object" && Array.isArray((v as RadarResult).items) && Array.isArray((v as RadarResult).takeaways);

/** Every top-level {...} in a text, in order (braces inside strings do not count). */
export function jsonObjects(text: string): unknown[] {
  const out: unknown[] = [];
  let depth = 0;
  let start = -1;
  let inString = false;
  let escaped = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (inString) {
      if (escaped) escaped = false;
      else if (c === "\\") escaped = true;
      else if (c === '"') inString = false;
      continue;
    }
    if (c === '"') inString = depth > 0;
    else if (c === "{") {
      if (depth === 0) start = i;
      depth++;
    } else if (c === "}" && depth > 0) {
      depth--;
      if (depth === 0) {
        try {
          out.push(JSON.parse(text.slice(start, i + 1)));
        } catch {
          // Not JSON after all: skip it.
        }
      }
    }
  }
  return out;
}

/** Grok writes progress notes in the answer's shape while it searches ("Placeholder…", "Fetching…"). */
const DRAFT = /placeholder|must be replaced|searching now|^fetching|next,? i will|to be (verified|confirmed)|^todo\b/i;
const goodItems = (r: RadarResult) => clean(r).items.filter((i) => !DRAFT.test(i.summary)).length;

/**
 * Grok's `--output-format json` result → the radar answer. Its structured output is used when
 * valid. Otherwise the text holds several objects: drafts and progress notes written while Grok
 * searched, then (usually last) the real answer, so the object with the most real items wins
 * (the later one on a tie), and draft items are dropped from it.
 */
export function parseRadar(stdout: string): RadarResult | undefined {
  let envelope: { structuredOutput?: unknown; text?: string; result?: string } | undefined;
  try {
    envelope = JSON.parse(stdout);
  } catch {
    envelope = undefined;
  }
  if (isResult(envelope?.structuredOutput)) return clean(envelope.structuredOutput);
  const text = envelope ? (envelope.text ?? envelope.result ?? "") : stdout;
  const found = jsonObjects(text).filter(isResult);
  let best: RadarResult | undefined;
  for (const r of found) if (!best || goodItems(r) >= goodItems(best)) best = r;
  return best ? clean(best) : undefined;
}

function clean(r: RadarResult): RadarResult {
  const str = (v: unknown) => (typeof v === "string" ? v.trim() : "");
  return {
    items: r.items
      .map((i) => ({ date: str(i?.date), author: str(i?.author), url: str(i?.url), summary: str(i?.summary) }))
      .filter((i) => i.summary && /^https?:\/\//.test(i.url) && !DRAFT.test(i.summary)),
    takeaways: r.takeaways.map(str).filter((t) => t && !DRAFT.test(t)),
  };
}

/** What Claude reads back: the items, then the takeaways, under a reminder that none of it is checked yet. */
export function formatRadar(q: RadarQuery, r: RadarResult, left: number): string {
  if (!r.items.length && !r.takeaways.length) return `Radar found nothing about "${q.topic}" in the last ${q.days} day(s).`;
  const lines = [
    `Radar (Grok, X + web, last ${q.days} day(s)) — ${q.topic}`,
    "UNVERIFIED LEADS: open the link or the official docs before teaching or proposing anything from them.",
    "",
    ...r.items.map((i, n) => `${n + 1}. ${i.date || "no date"} · ${i.author || "unknown"} · ${i.url}\n   ${i.summary}`),
  ];
  if (r.takeaways.length) lines.push("", "Takeaways:", ...r.takeaways.map((t) => `- ${t}`));
  lines.push("", `Radar calls left today: ${left}.`);
  return lines.join("\n");
}

// ---- daily cap

export const radarQuotaFile = statePath("radar.json");
export const radarDailyLimit = () => Math.max(1, Number(process.env.CTUI_RADAR_LIMIT) || 10);

/** Takes one call from today's cap; false when it is used up. The counter resets at local midnight. */
export function takeRadarCall(file = radarQuotaFile, limit = radarDailyLimit(), now = new Date()): { ok: boolean; used: number; limit: number } {
  const day = localDay(now);
  let used = 0;
  try {
    const saved = JSON.parse(readFileSync(file, "utf8")) as { day?: string; used?: number };
    if (saved.day === day) used = Number(saved.used) || 0;
  } catch {
    // No file yet, or unreadable: start the day at zero.
  }
  if (used >= limit) return { ok: false, used, limit };
  used++;
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify({ day, used }));
  return { ok: true, used, limit };
}

// ---- running Grok

let available: boolean | undefined;
/** The Grok CLI is installed here (it must also be logged in; a failed call says so). */
export function radarAvailable(bin = "grok"): boolean {
  if (available === undefined) available = spawnSync(bin, ["--version"], { stdio: "ignore", timeout: 5000 }).status === 0;
  return available;
}

/** Runs one radar search. Throws with Grok's own message when it fails or times out. */
export function runRadar(q: RadarQuery, opts: { bin?: string; timeoutMs?: number } = {}): Promise<RadarResult> {
  const dir = mkdtempSync(join(tmpdir(), "phx-radar-"));
  return new Promise<RadarResult>((resolve, reject) => {
    // SHELL=/bin/sh: Grok's tools then run without the user's shell startup files.
    const proc = spawn(opts.bin ?? "grok", radarArgs(radarPrompt(q)), { cwd: dir, env: { ...process.env, SHELL: "/bin/sh" }, stdio: ["ignore", "pipe", "pipe"] });
    let stdout = "";
    let stderr = "";
    proc.stdout.on("data", (c: Buffer) => (stdout += c.toString()));
    proc.stderr.on("data", (c: Buffer) => (stderr = (stderr + c.toString()).slice(-2000)));
    const timer = setTimeout(() => {
      proc.kill("SIGTERM");
      reject(new Error(`Grok took longer than ${Math.round((opts.timeoutMs ?? 300_000) / 1000)} s`));
    }, opts.timeoutMs ?? 300_000);
    proc.on("error", (e) => {
      clearTimeout(timer);
      reject(new Error(`could not start grok: ${e.message}`));
    });
    proc.on("close", (code) => {
      clearTimeout(timer);
      const parsed = parseRadar(stdout);
      if (parsed) return resolve(parsed);
      const why = stderr.trim().split("\n").at(-1) || stdout.trim().slice(0, 300) || `exit code ${code}`;
      reject(new Error(`Grok gave no usable answer: ${why}`));
    });
  }).finally(() => {
    if (existsSync(dir)) rmSync(dir, { recursive: true, force: true });
  });
}
