import { afterEach, describe, expect, test } from "bun:test";
import { checkDeepseekKey, deepseekCost, deepseekModel, deepseekPeak, deepseekRate, isDeepseekModel, normalizeModelId } from "./deepseek.js";

const PEAK = new Date("2026-12-14T02:00:00Z"); // a Monday
const OFF = new Date("2026-12-14T12:00:00Z");
const SUNDAY = new Date("2026-12-13T02:00:00Z");

describe("names", () => {
  test("every way of naming a tier reaches the API's own name", () => {
    for (const n of ["deepclaude pro", "DeepClaude-Pro", "deepseek-v4-pro"]) expect([n, normalizeModelId(n), deepseekModel(n)]).toEqual([n, "deepclaude-pro", "deepseek-v4-pro"]);
    for (const n of ["deepclaude flash", "deepseek", "deepseek-flash"]) expect([n, normalizeModelId(n), deepseekModel(n)]).toEqual([n, "deepclaude-flash", "deepseek-flash"]);
  });

  test("Claude, Grok, the free model and a bare deepclaude are not the paid DeepSeek", () => {
    for (const n of [undefined, "", "sonnet", "grok", "free", "deepseek/deepseek-v4.1-flash", "deepclaude"]) expect([n, isDeepseekModel(n)]).toEqual([n, false]);
    expect(normalizeModelId("deepclaude")).toBe("deepclaude"); // so the command can ask which
  });
});

describe("cost", () => {
  const M = 1_000_000;
  test("hits, misses and output have their own price; writes are misses", () => {
    expect(deepseekCost({ "deepseek-flash": { inputTokens: M } }, PEAK)).toBeCloseTo(0.3);
    expect(deepseekCost({ "deepseek-flash": { cacheCreationInputTokens: M } }, PEAK)).toBeCloseTo(0.3);
    expect(deepseekCost({ "deepseek-flash": { cacheReadInputTokens: M } }, PEAK)).toBeCloseTo(0.006);
    expect(deepseekCost({ "deepseek-v4-pro": { outputTokens: M } }, PEAK)).toBeCloseTo(3.96);
  });

  test("half outside the peak, and models add up", () => {
    const usage = { "deepseek-flash": { inputTokens: M }, "deepseek-v4-pro": { inputTokens: M } };
    expect(deepseekCost(usage, PEAK)).toBeCloseTo(1.62);
    for (const at of [OFF, SUNDAY]) expect(deepseekCost(usage, at)).toBeCloseTo(0.81);
    expect(deepseekRate("deepclaude-pro", OFF).miss).toBeCloseTo(0.66);
  });

  test("an unknown name is charged as Flash, never as nothing", () => {
    expect(deepseekCost({ "deepseek-v4-flash": { inputTokens: M } }, PEAK)).toBeCloseTo(0.3);
    expect(deepseekCost({}, PEAK)).toBe(0);
  });
});

test("the peak says when it ends, and skips the weekend", () => {
  const at = (iso: string) => {
    const p = deepseekPeak(new Date(iso));
    return [p.peak, p.until.toISOString().slice(0, 16)];
  };
  expect(at("2026-12-14T02:30:00Z")).toEqual([true, "2026-12-14T04:00"]);
  expect(at("2026-12-14T04:00:00Z")).toEqual([false, "2026-12-14T06:00"]);
  expect(at("2026-12-18T10:00:00Z")).toEqual([false, "2026-12-21T01:00"]); // Friday to Monday
});

describe("checking a key before saving it", () => {
  const real = globalThis.fetch;
  afterEach(() => void (globalThis.fetch = real));
  const answers = (fn: () => Promise<Response>) => {
    let calls = 0;
    globalThis.fetch = (() => (calls++, fn())) as unknown as typeof fetch;
    return () => calls;
  };

  test("what is not a key is refused without asking anyone", async () => {
    const calls = answers(async () => new Response("{}"));
    expect(await checkDeepseekKey("hello")).toContain("sk-");
    expect(calls()).toBe(0);
  });
  test("refused by DeepSeek, or good; offline does not block saving", async () => {
    answers(async () => new Response("", { status: 401 }));
    expect(await checkDeepseekKey("sk-x")).toContain("refused");
    answers(async () => Response.json({ balance_infos: [{ currency: "USD", total_balance: "1.5" }] }));
    expect(await checkDeepseekKey(" sk-x ")).toBeUndefined();
    answers(async () => Promise.reject(new Error("offline")));
    expect(await checkDeepseekKey("sk-x")).toBeUndefined();
  });
});
