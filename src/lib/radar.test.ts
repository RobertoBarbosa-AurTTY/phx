import { afterEach, describe, expect, test } from "bun:test";
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { clampDays, formatRadar, jsonObjects, parseRadar, radarArgs, radarPrompt, runRadar, takeRadarCall } from "./radar.js";

const temps: string[] = [];
const temp = () => {
  const d = mkdtempSync(join(tmpdir(), "phx-radar-test-"));
  temps.push(d);
  return d;
};
afterEach(() => {
  for (const d of temps.splice(0)) rmSync(d, { recursive: true, force: true });
});

const item = { date: "2026-12-18", author: "Ana (@ana)", url: "https://x.com/ana/status/1", summary: "MCP gained a new transport." };

/** A fake grok that prints `stdout` (and exits with `code`), so runRadar never calls the real one. */
function fakeGrok(stdout: string, code = 0, sleep = 0): string {
  const dir = temp();
  const out = join(dir, "out.txt");
  writeFileSync(out, stdout);
  const bin = join(dir, "grok");
  writeFileSync(bin, `#!/bin/sh\n${sleep ? `sleep ${sleep}\n` : ""}cat '${out}'\necho "grok: something failed" >&2\nexit ${code}\n`);
  chmodSync(bin, 0o755);
  return bin;
}

describe("parseRadar", () => {
  test("uses Grok's structured output when it is valid", () => {
    const r = parseRadar(JSON.stringify({ structuredOutput: { items: [item], takeaways: ["learn it"] }, text: "" }));
    expect(r).toEqual({ items: [item], takeaways: ["learn it"] });
  });

  test("an empty draft object followed by the real one (as Grok really answers) gives the real one", () => {
    const text = `{"items":[],"takeaways":[]}\n\n${JSON.stringify({ items: [item], takeaways: ["a"] })}`;
    const r = parseRadar(JSON.stringify({ structuredOutput: null, structuredOutputError: "trailing characters", is_error: true, text }));
    expect(r?.items).toEqual([item]);
  });

  test("Grok's drafts and progress notes lose to the object with the most real items", () => {
    const draft = { items: [{ ...item, summary: "Placeholder — must be replaced with a verified post." }], takeaways: ["Placeholder."] };
    const progress = { items: [{ ...item, summary: "Fetching the official post now." }], takeaways: [] };
    const real = { items: [item, { ...item, url: "https://x.com/b/status/2" }], takeaways: ["use it"] };
    const mixed = { items: [item, { ...item, url: "https://x.com/fake/status/1869300000000000000", summary: "Placeholder — searching now." }], takeaways: [] };
    expect(parseRadar(JSON.stringify({ text: [mixed, real, progress, draft].map((o) => JSON.stringify(o)).join("\n\n") }))).toEqual(real);
    // Alone, a mixed object keeps only its real items.
    expect(parseRadar(JSON.stringify({ text: JSON.stringify(mixed) }))?.items).toEqual([item]);
  });

  test("items without a real link or summary are dropped", () => {
    const text = JSON.stringify({ items: [item, { ...item, url: "x.com/no-scheme" }, { ...item, summary: "" }], takeaways: [] });
    expect(parseRadar(JSON.stringify({ text }))?.items).toEqual([item]);
  });

  test("text that holds no answer gives undefined", () => {
    expect(parseRadar(JSON.stringify({ text: "sorry, I could not search" }))).toBeUndefined();
    expect(parseRadar("not json at all")).toBeUndefined();
  });

  test("braces inside strings do not confuse the object scan", () => {
    expect(jsonObjects('noise {"a":"} { not the end"} more {"b":1}')).toEqual([{ a: "} { not the end" }, { b: 1 }]);
  });
});

describe("query", () => {
  test("days are kept between 1 and 30, 14 when missing", () => {
    expect([clampDays(0), clampDays(45), clampDays("7"), clampDays(undefined)]).toEqual([1, 30, 7, 14]);
  });

  test("Grok runs one turn, read-only, without memory, with the schema", () => {
    const args = radarArgs(radarPrompt({ topic: "MCP", days: 7 }));
    expect(args).toContain("--no-memory");
    expect(args.slice(args.indexOf("--permission-mode"), args.indexOf("--permission-mode") + 2)).toEqual(["--permission-mode", "plan"]);
    expect(args[args.indexOf("-p") + 1]).toContain("last 7 day(s)");
  });

  test("the answer for Claude says the leads are unverified and how many calls are left", () => {
    const text = formatRadar({ topic: "MCP", days: 14 }, { items: [item], takeaways: ["try it"] }, 7);
    expect(text).toContain("UNVERIFIED LEADS");
    expect(text).toContain(item.url);
    expect(text).toContain("Radar calls left today: 7.");
    expect(formatRadar({ topic: "MCP", days: 14 }, { items: [], takeaways: [] }, 7)).toContain("found nothing");
  });
});

describe("daily cap", () => {
  test("stops at the limit and starts over the next day", () => {
    const file = join(temp(), "radar.json");
    const day1 = new Date(2026, 11, 20, 10);
    expect(takeRadarCall(file, 2, day1)).toEqual({ ok: true, used: 1, limit: 2 });
    expect(takeRadarCall(file, 2, day1).ok).toBe(true);
    expect(takeRadarCall(file, 2, day1)).toEqual({ ok: false, used: 2, limit: 2 });
    expect(takeRadarCall(file, 2, new Date(2026, 11, 21, 0, 5))).toEqual({ ok: true, used: 1, limit: 2 });
  });
});

describe("runRadar", () => {
  test("returns what Grok found", async () => {
    const bin = fakeGrok(JSON.stringify({ text: JSON.stringify({ items: [item], takeaways: ["x"] }) }));
    expect((await runRadar({ topic: "MCP", days: 7 }, { bin })).items).toEqual([item]);
  });

  test("a failed Grok call says why", async () => {
    const bin = fakeGrok("", 1);
    await expect(runRadar({ topic: "MCP", days: 7 }, { bin })).rejects.toThrow("grok: something failed");
  });

  test("a Grok that hangs is stopped", async () => {
    const bin = fakeGrok("{}", 0, 5);
    await expect(runRadar({ topic: "MCP", days: 7 }, { bin, timeoutMs: 300 })).rejects.toThrow("longer than");
  });
});

describe("radar MCP server", () => {
  test("lists radar_search and answers a call through a fake grok, counting the cap", async () => {
    const bin = fakeGrok(JSON.stringify({ text: JSON.stringify({ items: [item], takeaways: ["x"] }) }));
    const state = temp();
    const server = Bun.spawn([process.execPath, "run", resolve(import.meta.dir, "../mcp/radar.ts")], {
      stdin: "pipe",
      stdout: "pipe",
      env: { ...process.env, PATH: `${join(bin, "..")}:${process.env.PATH}`, XDG_STATE_HOME: state, CTUI_RADAR_LIMIT: "1" },
    });
    const reader = server.stdout.getReader();
    let buffer = "";
    const next = async (): Promise<any> => {
      while (!buffer.includes("\n")) buffer += new TextDecoder().decode((await reader.read()).value);
      const [line, ...rest] = buffer.split("\n");
      buffer = rest.join("\n");
      return JSON.parse(line!);
    };
    const ask = (id: number, method: string, params: object = {}) => {
      server.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
      server.stdin.flush();
      return next();
    };
    try {
      expect((await ask(1, "initialize")).result.serverInfo.name).toBe("radar");
      expect((await ask(2, "tools/list")).result.tools.map((t: { name: string }) => t.name)).toEqual(["radar_search"]);
      const ok = await ask(3, "tools/call", { name: "radar_search", arguments: { topic: "MCP" } });
      expect(ok.result.isError).toBeUndefined();
      expect(ok.result.content[0].text).toContain(item.url);
      const capped = await ask(4, "tools/call", { name: "radar_search", arguments: { topic: "MCP" } });
      expect(capped.result.isError).toBe(true);
      expect(capped.result.content[0].text).toContain("daily limit");
    } finally {
      server.kill();
    }
  });
});
