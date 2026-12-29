import { describe, expect, test } from "bun:test";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { readTranscript, transcriptUsage } from "./history.js";

const line = (o: object) => JSON.stringify(o);

describe("transcriptUsage", () => {
  test("context is the last answer's prompt; totals count each answer once, without subagents", () => {
    const dir = mkdtempSync(join(tmpdir(), "phx-transcript-"));
    const usage = (input: number, read: number, created: number, output: number) => ({ input_tokens: input, cache_read_input_tokens: read, cache_creation_input_tokens: created, output_tokens: output });
    writeFileSync(
      join(dir, "s1.jsonl"),
      [
        line({ type: "user", message: { content: "oi" } }),
        line({ type: "assistant", message: { id: "m1", content: [{ type: "thinking" }], usage: usage(10, 0, 1000, 5) } }),
        line({ type: "assistant", message: { id: "m1", content: [{ type: "text", text: "Olá." }], usage: usage(10, 0, 1000, 5) } }),
        line({ type: "assistant", isSidechain: true, message: { id: "sub", usage: usage(9999, 0, 0, 9999) } }),
        line({ type: "assistant", message: { id: "m2", content: [{ type: "text", text: "Pronto." }], usage: usage(20, 1000, 200, 7) } }),
      ].join("\n"),
    );
    expect(transcriptUsage("/x", "s1", dir)).toEqual({ contextUsed: 1220, tokensIn: 2230, tokensOut: 12, cacheRead: 1000 });
  });

  test("a session that is gone used nothing", () => {
    expect(transcriptUsage("/x", "nope", mkdtempSync(join(tmpdir(), "phx-transcript-")))).toEqual({ contextUsed: 0, tokensIn: 0, tokensOut: 0, cacheRead: 0 });
  });
});

describe("readTranscript", () => {
  test("keeps what the user typed and the answer text, in order", () => {
    const dir = mkdtempSync(join(tmpdir(), "phx-transcript-"));
    writeFileSync(
      join(dir, "s1.jsonl"),
      [
        line({ type: "session-owner" }),
        line({ type: "user", message: { content: "<command-name>/clear</command-name>" } }),
        line({ type: "user", isMeta: true, message: { content: "caveat" } }),
        line({ type: "user", message: { content: "oi" } }),
        line({ type: "assistant", message: { content: [{ type: "thinking", thinking: "..." }] } }),
        line({ type: "assistant", message: { content: [{ type: "text", text: "Olá." }] } }),
        line({ type: "assistant", message: { content: [{ type: "tool_use", name: "Bash" }] } }),
        line({ type: "user", message: { content: [{ type: "tool_result", content: "ok" }] } }),
        line({ type: "assistant", message: { content: [{ type: "text", text: "Pronto." }] } }),
        line({ type: "user", isSidechain: true, message: { content: "subagent" } }),
        line({ type: "user", message: { content: [{ type: "text", text: "valeu" }] } }),
        "not json",
      ].join("\n"),
    );
    expect(readTranscript("/x", "s1", dir)).toEqual([
      { role: "user", text: "oi" },
      { role: "assistant", text: "Olá.\n\nPronto." },
      { role: "user", text: "valeu" },
    ]);
  });

  test("a session that is gone gives no messages", () => {
    expect(readTranscript("/x", "nope", mkdtempSync(join(tmpdir(), "phx-transcript-")))).toEqual([]);
  });
});
