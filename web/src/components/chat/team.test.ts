import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { AgentRun, Block } from "@/lib/engine";
import { Team, TeamBar } from "./team";

const agent = (id: string, status: AgentRun["status"]): AgentRun => ({ id, name: `n-${id}`, task: `task ${id}`, status, startedAt: 0, lastAt: 0, actions: 2, log: [{ at: 0, text: `step ${id}` }] });
const block = (...agents: AgentRun[]): Extract<Block, { kind: "team" }> => ({ kind: "team", id: "t", agents });

test("the block has every agent, and how many are in each state", () => {
  const html = renderToStaticMarkup(createElement(Team, { b: block(agent("1", "running"), agent("2", "ok"), agent("3", "ok")) }));
  for (const text of ["3 agents", "1 running", "2 done", "n-1", "task 3", "2 actions", "step 1"]) expect(html).toContain(text);
});

test("the bar is there only while an agent works, and names only those", () => {
  const html = renderToStaticMarkup(createElement(TeamBar, { blocks: [block(agent("1", "running"), agent("2", "ok"))] }));
  expect(html).toContain("1 agent working");
  expect(html).toContain("n-1: step 1");
  expect(html).not.toContain("n-2");
  expect(renderToStaticMarkup(createElement(TeamBar, { blocks: [block(agent("2", "ok"))] }))).toBe("");
});
