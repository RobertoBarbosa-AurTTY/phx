import { expect, test } from "vitest";
import type { AgentRun } from "./engine";
import { QUIET_MS, centerIn, doing } from "./team";

const agent = (over: Partial<AgentRun> = {}): AgentRun => ({ id: "1", name: "reader", task: "read", status: "running", startedAt: 0, lastAt: 0, actions: 1, log: [{ at: 0, text: "Reading a.txt" }], ...over });

test("what it is doing, how it ended, and the first line of its report", () => {
  expect(doing(agent(), 1000)).toBe("Reading a.txt");
  expect(doing(agent({ log: [] }), 1000)).toBe("starting…");
  expect(doing(agent(), QUIET_MS)).toBe("no new action for 1m30 · last: Reading a.txt");
  expect(doing(agent({ status: "error" }), 0)).toBe("failed");
  expect(doing(agent({ status: "ok", report: "\nfound it\nmore" }), 0)).toBe("found it");
});

test("showing an agent moves only the conversation, to its middle", () => {
  const moved: number[] = [];
  const at = (top: number, height: number) => ({ getBoundingClientRect: () => ({ top, height }) });
  centerIn({ ...at(100, 600), scrollBy: (to) => void moved.push(to.top) }, at(-200, 100));
  expect(moved).toEqual([-550]);
});
