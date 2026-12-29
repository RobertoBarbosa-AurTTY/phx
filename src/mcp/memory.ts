#!/usr/bin/env bun
// Memory MCP server: phx starts it for every session so the agent keeps "where we stopped" and
// reads past conversations of the project. CTUI_PROJECT_DIR names the project.
import { readSession, readState, saveState, sessionNames, sessionTitle } from "../lib/memory.js";
import { serveTools } from "./stdio.js";

const cwd = process.env.CTUI_PROJECT_DIR || process.cwd();

const text = (description: string) => ({ type: "string", description });

const TOOLS = [
  {
    name: "memory_save",
    description: "Saves where the work on this project stopped. It replaces the previous state, so send everything still true.",
    inputSchema: {
      type: "object",
      properties: {
        goal: text("what the user is trying to achieve"),
        done: text("what is finished"),
        pending: text("what is left, and the next step"),
        decisions: text("decisions taken and why"),
      },
      required: ["goal", "done", "pending"],
    },
  },
  {
    name: "memory_read",
    description: "Without arguments: the saved state and the list of past conversations. With `session` (a name from that list): that conversation.",
    inputSchema: { type: "object", properties: { session: text("name of a past conversation") } },
  },
];

async function call(name: string, args: Record<string, unknown>): Promise<string> {
  const str = (key: string) => (typeof args[key] === "string" ? (args[key] as string) : "");
  switch (name) {
    case "memory_save": {
      if (!str("goal").trim()) throw new Error("goal is required");
      saveState(cwd, { goal: str("goal"), done: str("done"), pending: str("pending"), decisions: str("decisions") });
      return "state saved";
    }
    case "memory_read": {
      const session = str("session");
      if (session) {
        const note = readSession(cwd, session);
        if (!note) throw new Error(`no conversation named ${session}`);
        return note;
      }
      const list = sessionNames(cwd).reverse().map((n) => `- ${n}: ${sessionTitle(cwd, n)}`);
      return [readState(cwd) || "no saved state", list.join("\n") || "no past conversations"].join("\n\n");
    }
  }
  throw new Error(`unknown tool: ${name}`);
}

serveTools("memory", TOOLS, call);
