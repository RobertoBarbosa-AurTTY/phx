import { expect, test } from "bun:test";
import { flashFailures, hashRequest, QuotaError, run, usageWarning, withFallback } from "./deepseek.js";

const now = new Date("2026-12-17T20:00:00Z");
const usage = (key: string, n: number) => Array.from({ length: n }, () => ({ at: "2026-12-17T10:00:00Z", key }));

test("usageWarning: warns when paid calls outnumber the free ones", () => {
  expect(usageWarning([...usage("paid", 5), ...usage("A", 1)], now)).toContain("5 paid calls against 1 free");
});

test("usageWarning: quiet with little usage, with the free ones keeping up, or on another day", () => {
  expect(usageWarning(usage("paid", 2), now)).toEqual("");
  expect(usageWarning([...usage("paid", 4), ...usage("B", 4)], now)).toEqual("");
  expect(usageWarning([{ at: "2026-12-16T10:00:00Z", key: "paid" }, { at: "2026-12-16T10:00:00Z", key: "paid" }, { at: "2026-12-16T10:00:00Z", key: "paid" }], now)).toEqual("");
});

test("withFallback: uses the requested key when it answers", async () => {
  const r = await withFallback("A", (c) => Promise.resolve(`ok ${c}`));
  expect(r).toEqual({ output: "ok A", key: "A" });
});

test("withFallback: an exhausted quota moves to the other key", async () => {
  const r = await withFallback("A", (c) => c === "A" ? Promise.reject(new QuotaError("quota A")) : Promise.resolve("ok B"));
  expect(r).toEqual({ output: "ok B", key: "B" });
});

test("withFallback: both out of quota become a single error", async () => {
  await expect(withFallback("B", (c) => Promise.reject(new QuotaError(`quota ${c}`)))).rejects.toThrow("key A too");
});

test("withFallback: an error that is not about quota does not switch keys", async () => {
  let calls = 0;
  await expect(withFallback("A", () => (calls++, Promise.reject(new Error("500"))))).rejects.toThrow("500");
  expect(calls).toEqual(1);
});

const ev = (extra: Record<string, unknown>) => ({ at: "2026-12-17T19:00:00Z", level: "flash", project: "p", ...extra });

test("flashFailures: counts failed, empty and a test that did not pass", () => {
  const e = [ev({ event: "failed" }), ev({ event: "empty" }), ev({ event: "created", test: 1 }), ev({ event: "created", test: 0 }), ev({ event: "created" })];
  expect(flashFailures(e, "p", now.getTime())).toEqual(3);
});

test("flashFailures: ignores another project, the pro level and events older than 2 h", () => {
  const e = [ev({ event: "failed", project: "other" }), ev({ event: "failed", level: "pro" }), ev({ event: "failed", at: "2026-12-17T16:00:00Z" })];
  expect(flashFailures(e, "p", now.getTime())).toEqual(0);
});

test("hashRequest: same for the same request, different if anything changes", async () => {
  const a = await hashRequest("s", "request", 3000);
  expect(await hashRequest("s", "request", 3000)).toBe(a);
  expect(await hashRequest("s", "request2", 3000)).not.toBe(a);
  expect(await hashRequest("other", "request", 3000)).not.toBe(a);
  expect(await hashRequest("s", "request", 1000)).not.toBe(a);
});

test("run: the real exit code, and a killed process never looks like a success", async () => {
  expect((await run("sh", ["-c", "echo out; echo err >&2; exit 3"]))).toEqual({ code: 3, stdout: "out\n", stderr: "err\n" });
  expect((await run("sleep", ["5"], { timeoutMs: 50 })).code).toBe(137);
  await expect(run("phx-no-such-program", [])).rejects.toThrow();
});
