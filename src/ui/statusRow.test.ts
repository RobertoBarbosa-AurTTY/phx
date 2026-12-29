import { describe, expect, test } from "bun:test";
import type { Tab } from "../state/types.js";
import { segsWidth } from "../text/segments.js";
import { themeByName } from "../theme.js";
import { elapsed } from "../lib/format.js";
import { resetsIn, statusRow } from "./chrome.js";

const now = Date.UTC(2026, 11, 19, 12, 0, 0);
const tab = (over: Partial<Tab> = {}): Tab =>
  ({ blocks: [], mode: "agent", busy: false, tokensIn: 12_000, tokensOut: 3_000, cacheRead: 9_700, contextUsed: 12_000, contextWindow: 200_000, branch: "main", ...over }) as Tab;
const app = { effort: "medium", agent: "Analytical", sync: "idle" as const, now, spinner: "✻", limits: { session: 0.1, week: 0.64, sessionResets: now / 1000 + 4 * 3600, at: now } };
const text = (cols: number, over?: Partial<Tab>) => statusRow(tab(over), cols, themeByName("onyx"), app).segs.map((s) => s.text).join("");

describe("status bar", () => {
  test("wide: every group, with absolute context and the session reset", () => {
    const s = text(200);
    expect(s).toContain("AGENT");
    expect(s).toContain("12k/200k");
    expect(s).toContain("81%");
    expect(s).toContain("4h");
    expect(s).toContain("^k commands");
  });

  test("busy: the pill shows the turn's time", () => {
    expect(text(200, { busy: true, blocks: [{ kind: "user", id: "u", text: "x", at: now - 12_000 }] })).toContain("✻ AGENT 12s");
  });

  test("new conversation: a dash instead of an empty context bar", () => {
    expect(text(200, { contextUsed: 0 })).toContain("ctx —");
  });

  test("narrow terminals drop whole groups and always fill the row exactly", () => {
    for (const cols of [80, 100, 120, 150, 200]) expect(segsWidth(statusRow(tab(), cols, themeByName("onyx"), app).segs)).toBe(cols);
    const narrow = text(100);
    expect(narrow).toContain("^k");
    expect(narrow).not.toContain("↑12k");
  });

  test("elapsed and resetsIn", () => {
    expect(elapsed(12_000)).toBe("12s");
    expect(elapsed(125_000)).toBe("2m05");
    expect(resetsIn(now / 1000 + 42 * 60, now)).toBe("42m");
    expect(resetsIn(now / 1000 + 4 * 3600, now)).toBe("4h");
  });
});

describe("DeepClaude economy", () => {
  test("plain Claude below 70% of the week; economy at 70% or more, until the week resets", async () => {
    const { economyOn } = await import("../providers/orchestrator.js");
    expect(economyOn(undefined)).toBe(false);
    expect(economyOn({ week: 0.69, at: now }, now)).toBe(false);
    expect(economyOn({ week: 0.7, at: now }, now)).toBe(true);
    expect(economyOn({ week: 0.95, weekResets: now / 1000 - 60, at: now }, now)).toBe(false);
  });

  test("the bar names what runs: claude below the line, deepclaude economy above", () => {
    const bar = (economy: boolean) =>
      statusRow(tab({ model: "orchestrator" }), 200, themeByName("onyx"), { ...app, economy }).segs.map((s) => s.text).join("");
    expect(bar(false)).toContain("claude ▾");
    expect(bar(false)).not.toContain("deepclaude");
    expect(bar(true)).toContain("deepclaude ▾ economy");
  });
});
