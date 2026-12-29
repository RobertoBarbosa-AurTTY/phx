#!/usr/bin/env bun
// Radar MCP server (stdio, newline-delimited JSON-RPC): Phoenix A starts it when the Grok CLI is
// installed, so Claude can ask Grok what is new on X and the web. Each call asks the user first
// (the tool is not auto-allowed) and counts against a daily cap. Logic in src/lib/radar.ts.
import { redact } from "../lib/redact.js";
import { type RadarQuery, clampDays, formatRadar, runRadar, takeRadarCall } from "../lib/radar.js";
import { serveTools } from "./stdio.js";

const TOOLS = [
  {
    name: "radar_search",
    description:
      "Asks Grok what is new on X and the web about a topic: recent posts, releases and discussions, " +
      "each with date, author and link. Use it for fresh information (new tools, releases, breaking changes, " +
      "what practitioners report), not for fundamentals. Results are unverified leads: check the link or the " +
      "official docs before relying on them. Slow (about a minute) and capped per day.",
    inputSchema: {
      type: "object",
      properties: {
        topic: { type: "string", description: "what to look for, specific (e.g. 'MCP spec changes', 'prompt caching in agent frameworks')" },
        days: { type: "number", description: "how far back, 1–30 days (default 14)" },
        focus: { type: "string", description: "optional: what matters most in the answer" },
      },
      required: ["topic"],
    },
  },
];

async function call(name: string, args: Record<string, unknown>): Promise<string> {
  if (name !== "radar_search") throw new Error(`unknown tool: ${name}`);
  // Everything that leaves the machine goes through the same filter as the chat.
  const clean = (v: unknown) => redact(String(v ?? ""), process.cwd()).text.trim();
  const q: RadarQuery = { topic: clean(args.topic), days: clampDays(args.days ?? 14), focus: clean(args.focus) || undefined };
  if (!q.topic) throw new Error("topic is required");
  const quota = takeRadarCall();
  if (!quota.ok) throw new Error(`radar daily limit used up (${quota.limit}/${quota.limit}); it resets at midnight. Go on without it.`);
  const result = await runRadar(q);
  return formatRadar(q, result, quota.limit - quota.used);
}

serveTools("radar", TOOLS, call);
