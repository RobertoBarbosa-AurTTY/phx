import { expect, test } from "vitest";
import { type AgentEvent, coordinator, costsOf, inReach, lineOf, lookOf, membersOf, NODE, onDeepSeek, partsOf, placeRun, reasonOf, type Role, runsOf, seenPart, standing, tally, timeline, tryOut } from "./agentops";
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
const seen = (more: AgentEvent[] = [], live = ["b"]) => runsOf({ events: [...events, ...more], current: [{ tab: "t1", run: "r", live }], unfinished: [] });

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
  const runs = runsOf({ events: [start("x", 1), run("one", 2), run("two", 3)], current: [], unfinished: [] });
  expect(runs.map((r) => [r.id, r.agents.length])).toEqual([["two", 0], ["one", 0]]);
});

test("who coordinates waits for the user first, then for its agents", () => {
  const [r] = seen();
  expect(coordinator(r!, { busy: true, asking: true }).text).toBe("waiting for you");
  expect(coordinator(r!, { busy: true, asking: true }).look).toBe("waiting");
  expect(coordinator(r!, { busy: true, asking: false })).toEqual({ look: "running", text: "waiting for 1 agent" });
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

/** What a node takes: the circle and the text at its right. */
const boxOf = (n: { x: number; y: number }) => ({ left: n.x - NODE.r, right: n.x + NODE.r + NODE.text, top: n.y - NODE.r, bottom: n.y + NODE.r });

test("no node is over another, and all are inside the drawing", () => {
  for (const needs of [[[]], [[], []], [[], [], [], [], []], Array.from({ length: 9 }, () => []), [[], [0], [0], [0], [1, 2, 3]]]) {
    const { top, nodes, width, height } = placeRun(needs);
    const all = [top, ...nodes].map(boxOf);
    for (const [i, a] of all.entries()) {
      expect(a.left >= 0 && a.right <= width && a.top >= 0 && a.bottom <= height).toBe(true);
      for (const b of all.slice(i + 1)) expect(a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top).toBe(true);
    }
  }
});

test("a line past other rows never goes behind a node", () => {
  // The last needs the first too; five side by side take two rows.
  for (const needs of [[[], [0], [0], [1, 2, 0]], [[], [], [], [], [], [0, 1, 2, 3, 4]], [[], [0], [1], [2, 0]]]) {
    const { top, nodes, edges } = placeRun(needs);
    const long = edges.filter((e) => e.way);
    expect(long.length).toBeGreaterThan(0);
    for (const { way, from, to } of long) {
      const [a, b] = [from === undefined ? top : nodes[from]!, nodes[to]!];
      const passed = nodes.filter((n) => n.y > a.y && n.y < b.y).map(boxOf);
      expect(passed.length).toBeGreaterThan(0);
      expect(passed.every((n) => way!.x < n.left || way!.x > n.right)).toBe(true);
    }
  }
});

test("a conversation without agents is there too, and works again when it acts after its end", () => {
  const act = (at: number): AgentEvent => ({ at, run: "r", kind: "action", doing: `Bash · ${at}`, actions: 0 });
  const of = (...more: AgentEvent[]) => runsOf({ events: [run("r", 0), act(1), { at: 2, run: "r", kind: "ended", status: "error", report: "no" }, ...more], current: [], unfinished: [] })[0]!;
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
  const costs = costsOf(runsOf({ events: more, current: [], unfinished: [] }));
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
    const [r] = runsOf({ events: [run("r", 0), task(1, "1", "pending"), task(1, "2", "pending", ["1"]), task(1, "3", "pending"), ...more], current: [{ tab: "t", run: "r", live: active ? ["a", "b"] : [] }], unfinished: [] });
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
  const { nodes, edges, steps } = placeRun([[], [0], [0, 1], []]);
  expect(nodes[0]!.y).toBe(nodes[3]!.y);
  expect(nodes[1]!.y).toBeGreaterThan(nodes[0]!.y);
  expect(nodes[2]!.y).toBeGreaterThan(nodes[1]!.y);
  // What needs nothing comes from who coordinates.
  expect(edges.map((e) => [e.from, e.to])).toEqual([[undefined, 0], [0, 1], [0, 2], [1, 2], [undefined, 3]]);
  expect(steps.map((s) => s.word)).toEqual(["first", "then", "last"]);
  expect(placeRun([[], []]).steps).toEqual([]);
  expect(placeRun([[1], [0]]).nodes).toHaveLength(2);
  expect(placeRun([])).toMatchObject({ nodes: [], edges: [] });
});

test("each part says in a few words what it is doing", () => {
  const task = (n: string, status: "pending" | "completed", needs: string[] = []): AgentEvent => ({ at: 1, run: "r", kind: "task", task: n, title: `t${n}`, status, needs });
  const start = (at: number, agent: string, n: string): AgentEvent => ({ at, run: "r", agent, kind: "started", task_number: n, name: "dev", task: "t", provider: "claude" });
  const all: AgentEvent[] = [
    run("r", 0),
    ...[task("1", "completed"), task("2", "pending"), task("3", "pending"), task("4", "pending", ["1", "2", "3"]), task("5", "pending"), task("6", "pending")],
    ...[start(1000, "a", "1"), start(1000, "b", "2"), start(1000, "c", "3"), start(1000, "d", "5")],
    { at: 66_000, run: "r", agent: "a", kind: "ended", status: "ok" },
    { at: 66_000, run: "r", agent: "b", kind: "action", doing: "Edit · month.ts", actions: 1 },
    { at: 66_000, run: "r", agent: "c", kind: "waiting", why: "your permission" },
    { at: 66_000, run: "r", agent: "d", kind: "ended", status: "error" },
  ];
  const [r] = runsOf({ events: all, current: [{ tab: "t", run: "r", live: ["b", "c"] }], unfinished: [] });
  const parts = partsOf(r!);
  const lines = parts.map((p) => lineOf(p, parts, true, 70_000));
  expect(lines.map((l) => l.text)).toEqual(["done in 1m05", "Edit · month.ts", "needs your permission", "starts after #2 and #3", "failed after 1m05", "not started yet"]);
  expect(tally(lines.map((l) => l.look))).toEqual({ done: 1, working: 1, waiting: 1, next: 2, failed: 1, stopped: 0, resumable: 0 });
});

test("who a conversation can call depends on its model", () => {
  const role = (standing: Role["standing"]): Role => ({ id: "x", name: "x", description: "", model: "m", can: [], minutes: 1, standing, prompt: "", path: "" });
  expect(["deepclaude-pro", "deepseek-v4-pro", "deepseek", "opus", "grok"].map(onDeepSeek)).toEqual([true, true, true, false, false]);
  expect((["ready", "deepseek", "off", "unconnected"] as const).map((s) => [inReach(role(s), false), inReach(role(s), true)])).toEqual([[true, true], [false, true], [false, false], [false, false]]);
});

test("one that was cut short is resumable in its own request, until it works again", () => {
  const cut = (run: string) => ({ id: "b", run, session: "s", worked_ms: 60_000, minutes: 30 });
  const of = (run: string, live: string[] = []) => runsOf({ events: [...events, { at: 9, run: "r", agent: "b", kind: "ended", status: "stopped" }], current: [{ tab: "t1", run: "r", live }], unfinished: [cut(run)] })[0]!;
  expect(of("r").agents.map((a) => a.status)).toEqual(["error", "resumable"]);
  expect(of("other").agents[1]!.status).toBe("stopped");
  expect(of("r", ["b"]).agents[1]!.cut).toBeUndefined();
  const parts = partsOf(of("r"));
  expect(lineOf(parts[1]!, parts, false, 10)).toEqual({ look: "resumable", text: "cut short · can be resumed" });
  expect(tally(["resumable", "stopped"])).toMatchObject({ resumable: 1, stopped: 1 });
});
