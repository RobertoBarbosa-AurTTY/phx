import { expect, test } from "vitest";
import { type AgentEvent, BOX, coordinator, costsOf, lookOf, membersOf, partsOf, placeRun, reasonOf, type Role, runsOf, seenPart, standing, timeline, tryOut } from "./agentops";
import { QUIET_MS } from "./team";

const run = (id: string, at: number): AgentEvent => ({ at, run: id, kind: "run", project: "p", title: id, provider: "claude", model: "opus" });
const start = (id: string, at: number, provider = "claude"): AgentEvent => ({ at, run: "r", agent: id, kind: "started", name: `n-${id}`, task: "t", provider });
const events: AgentEvent[] = [
  run("r", 0),
  start("a", 1),
  { at: 2, run: "r", agent: "a", kind: "action", doing: "Read", actions: 3, tokens: 900 },
  start("b", 3, "deepseek"),
  { at: 4, run: "r", agent: "b", kind: "waiting", why: "your permission" },
  { at: 5, run: "r", agent: "a", kind: "ended", status: "error" },
  { at: 6, run: "r", agent: "a", kind: "reported", report: "no" },
];
const seen = (more: AgentEvent[] = [], live = ["b"]) => runsOf({ events: [...events, ...more], current: [{ tab: "t1", run: "r", live }] });

test("each agent is what its events say, and nothing more", () => {
  const [r] = seen();
  expect(r).toMatchObject({ tab: "t1", lead: { status: "running", model: "opus" } });
  expect(r!.agents[0]).toMatchObject({ status: "error", actions: 3, tokens: 900, endedAt: 5, report: "no", attempts: 1 });
  expect(r!.agents[1]).toMatchObject({ status: "waiting", why: "your permission" });
  expect([r!.agents[1]!.tokens, r!.agents[1]!.model]).toEqual([undefined, undefined]);
});

test("one that never ended and is not followed is lost, not running", () => {
  expect(seen([], [])[0]!.agents.map((a) => a.status)).toEqual(["error", "lost"]);
});

test("started again: another attempt of the same agent", () => {
  const a = seen([start("a", 9)], ["a", "b"])[0]!.agents[0]!;
  expect(a).toMatchObject({ status: "running", attempts: 2, startedAt: 9, endedAt: undefined, report: undefined });
  expect([lookOf(a, 9 + QUIET_MS - 1), lookOf(a, 9 + QUIET_MS)]).toEqual(["running", "quiet"]);
});

test("events whose beginning was not read are left out; the newest run comes first", () => {
  const runs = runsOf({ events: [start("x", 1), run("one", 2), run("two", 3)], current: [] });
  expect(runs.map((r) => [r.id, r.agents.length])).toEqual([["two", 0], ["one", 0]]);
});

test("who coordinates waits for the user first, then for its agents", () => {
  const [r] = seen();
  expect(coordinator(r!, { busy: true, asking: true }).text).toBe("waiting for you");
  expect(coordinator(r!, { busy: true, asking: false }).text).toBe("waiting for 1 agent");
  const over = seen([], [])[0]!;
  expect([coordinator(over, { busy: true, asking: false }).look, coordinator(over, undefined).look]).toEqual(["running", "lost"]);
  const ended = seen([{ at: 9, run: "r", kind: "ended", status: "ok" }], [])[0]!;
  expect(coordinator(ended, { busy: false, asking: false }).look).toBe("ok");
});

test("the timeline is newest first and filters by what the agent is", () => {
  const runs = seen();
  expect(timeline(events, runs, {}).map((l) => l.at)).toEqual([6, 5, 4, 3, 2, 1, 0]);
  expect(timeline(events, runs, { provider: "deepseek" }).map((l) => l.at)).toEqual([4, 3]);
  expect(timeline(events, runs, { kind: "ended", status: "error" }).map((l) => l.at)).toEqual([5]);
});

test("no box is over another, and no line passes behind one", () => {
  for (const n of [1, 2, 5, 9]) {
    const { top, boxes, lines, width, height } = placeRun(Array.from({ length: n }, () => []));
    const all = [top, ...boxes];
    for (const [i, a] of all.entries()) {
      expect(a.x >= 0 && a.x + BOX.w <= width && a.y + BOX.h <= height).toBe(true);
      for (const b of all.slice(i + 1)) expect(Math.abs(a.x - b.x) >= BOX.w || Math.abs(a.y - b.y) >= BOX.h).toBe(true);
    }
    for (const d of lines) {
      const x = Number(d.match(/H([\d.]+)V/)![1]);
      expect(boxes.every((b) => x < b.x || x > b.x + BOX.w)).toBe(true);
    }
  }
});

test("a conversation without agents is there too, and works again when it acts after its end", () => {
  const act = (at: number): AgentEvent => ({ at, run: "r", kind: "action", doing: `Bash · ${at}`, actions: 0 });
  const of = (...more: AgentEvent[]) => runsOf({ events: [run("r", 0), act(1), { at: 2, run: "r", kind: "ended", status: "error", report: "no" }, ...more], current: [] })[0]!;
  expect(of()).toMatchObject({ agents: [], lead: { status: "error", endedAt: 2, actions: 1, report: "no" } });
  expect(of(act(3)).lead).toMatchObject({ status: "running", endedAt: undefined, actions: 2 });
});

test("the fixed agents come first, and any other registers itself", () => {
  const role = (id: string, standing: Role["standing"]): Role => ({ id, name: id.toUpperCase(), description: "", model: "m", can: ["read"], minutes: 30, standing, prompt: "", path: "" });
  const registered = (agent: string): AgentEvent => ({ at: 0, run: "", agent, kind: "registered" });
  const all = [...events, registered("Explore"), registered("fixed")];
  const members = membersOf({ events: all, team: [role("fixed", "ready"), role("later", "unconnected")] }, seen());
  expect(members.map((m) => [m.id, m.name, m.past.length, standing(m)])).toEqual([
    ["fixed", "FIXED", 0, "idle"],
    ["later", "LATER", 0, "unconnected"],
    ["Explore", "Explore", 0, "idle"],
    ["n-a", "n-a", 1, "idle"],
    ["n-b", "n-b", 1, "idle"],
  ]);
  expect(timeline(all, seen(), {}).some((l) => l.kind === "registered")).toBe(false);
  expect(timeline(all, seen(), { agent: "Explore" }, true)).toHaveLength(1);
});

test("the costs: exact by model, as told by agent, and nothing for what was not told", () => {
  const more: AgentEvent[] = [
    ...events,
    { at: 7, run: "r", agent: "a", kind: "reported", report: "done", tokens: 900 },
    { at: 8, run: "r", kind: "used", models: [{ model: "opus", input: 10, output: 5, cached: 100 }] },
    { at: 9, run: "r", kind: "used", models: [{ model: "opus", input: 1, output: 1, cached: 1 }] },
    { at: 10, run: "p", kind: "run", project: "x", title: "", provider: "deepseek", model: "pro" },
    { at: 11, run: "p", kind: "used", models: [{ model: "pro", input: 1, output: 1, cached: 1, usd: 0.5 }] },
    { at: 12, run: "z", kind: "run", project: "x", title: "", provider: "claude", model: "opus" },
  ];
  const costs = costsOf(runsOf({ events: more, current: [] }));
  expect(costs.models.map((m) => [m.model, m.requests, m.input, m.output, m.cached, m.usd])).toEqual([
    ["opus", 1, 11, 6, 101, undefined],
    ["pro", 1, 1, 1, 1, 0.5],
  ]);
  expect(costs.usd).toBe(0.5);
  expect(costs.untold).toBeGreaterThan(0);
  expect(costs.agents[0]).toMatchObject({ name: "n-a", tokens: 900 });
  expect(costs.agents.find((a) => a.name === "orchestrator")!.tokens).toBeUndefined();
  expect(costsOf([]).usd).toBeUndefined();
});

test("the team is tried with the cheap ones that only read", () => {
  const role = (id: string, model: string, can = ["read"], standing: Role["standing"] = "ready"): Role => ({ id, name: id, description: "", model, can, minutes: 30, standing, prompt: "", path: "" });
  expect(tryOut([role("o", "opus"), role("e", "haiku", ["read", "edit"]), role("x", "haiku", ["read"], "off"), role("h", "haiku")])).toContain("h and o at the same time.");
  expect(tryOut([role("e", "haiku", ["read", "edit"])])).toBeUndefined();
});

test("a task waits for what it needs, and says for what", () => {
  const task = (at: number, n: string, status: "pending" | "in_progress" | "completed", needs: string[] = []): AgentEvent => ({ at, run: "r", kind: "task", task: n, title: `t${n}`, status, needs, owner: "dev" });
  const start = (at: number, agent: string, n?: string): AgentEvent => ({ at, run: "r", agent, kind: "started", task_number: n, name: "dev", task: `#${n} t`, provider: "claude" });
  const look = (more: AgentEvent[], active = true) => {
    const [r] = runsOf({ events: [run("r", 0), task(1, "1", "pending"), task(1, "2", "pending", ["1"]), task(1, "3", "pending"), ...more], current: [{ tab: "t", run: "r", live: active ? ["a", "b"] : [] }] });
    const parts = partsOf(r!);
    return { parts, looks: parts.map((p) => seenPart(p, parts, active, 10).look), why: reasonOf(parts[1]!, parts, active, 10) };
  };
  expect(look([])).toMatchObject({ looks: ["pending", "blocked", "pending"], why: "Needs #1 t1, not started" });
  const going = [task(2, "1", "in_progress"), start(3, "a", "1"), { at: 4, run: "r", kind: "held", task: "2", why: "waits" } satisfies AgentEvent, { at: 5, run: "r", kind: "dropped", task: "3" } satisfies AgentEvent];
  const seen = look([...going, start(5, "b")]);
  expect(seen).toMatchObject({ looks: ["running", "blocked", "running"], why: "Needs #1 t1, still running" });
  expect(seen.parts[1]!.held).toBe("waits");
  const late: AgentEvent = { at: 6, run: "r", agent: "a", kind: "ended", status: "stopped", limit: 5 };
  expect(look([...going, late])).toMatchObject({ looks: ["timeout", "blocked"], why: "Needs #1 t1, out of time" });
  const ended: AgentEvent = { at: 6, run: "r", agent: "a", kind: "ended", status: "ok" };
  expect(look([...going, ended]).looks).toEqual(["running", "blocked"]);
  expect(look([...going, ended, task(7, "1", "completed")]).looks).toEqual(["ok", "pending"]);
  // Nobody works on it any more: it does not look as if it ran.
  expect(look([task(2, "1", "in_progress")], false).looks).toEqual(["stopped", "blocked", "pending"]);
});

test("each part is drawn below what it needs, also in a circle", () => {
  const { boxes, arrows, lines } = placeRun([[], [0], [0, 1], []]);
  expect(boxes[0]!.y).toBe(boxes[3]!.y);
  expect(boxes[1]!.y).toBeGreaterThan(boxes[0]!.y);
  expect(boxes[2]!.y).toBeGreaterThan(boxes[1]!.y);
  expect([arrows.length, lines.length]).toEqual([3, 4]);
  expect(new Set(boxes.map((b) => `${b.x} ${b.y}`)).size).toBe(4);
  expect(placeRun([[1], [0]]).boxes).toHaveLength(2);
});
