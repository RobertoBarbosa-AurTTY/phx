import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { SEEDS, agentId, loadAgents, parseAgent } from "./agents.js";
import { type Flow, SEED, flowRunsOn, flowsPrompt, loadFlows, parseFlow, parseSteps } from "./flows.js";

describe("agents", () => {
  test("reads the header, whatever the line ending, and leaves the rest as the prompt", () => {
    const a = parseAgent('---\r\nName: "My agent"\r\nmodel: opus\r\n# effort: high\r\n---\r\nBe brief.\r\n', "/x/my.md", true);
    expect(a).toMatchObject({ id: "my", name: "My agent", model: "opus", effort: undefined, prompt: "Be brief.", project: true });
  });
  test("a file without header is all prompt, named after itself", () => {
    expect(parseAgent("Be brief.\n---\nstill prompt", "/x/plain.md", false)).toMatchObject({ name: "plain", description: "", prompt: "Be brief.\n---\nstill prompt" });
  });
  test("a name becomes a safe file name", () => {
    expect(["Revisão de Código!", "../../etc", "  ", "日本"].map(agentId)).toEqual(["revisao-de-codigo", "etc", "", ""]);
  });
  test("the starter agents and flow are valid", () => {
    for (const [id, text] of Object.entries(SEEDS)) expect(parseAgent(text, `${id}.md`, false)).toMatchObject({ id, name: expect.stringMatching(/./), description: expect.stringMatching(/./) });
    // In the audited project, `bun run audit` would run a script of that project.
    expect(SEEDS.secaudit).toContain('cd "${PHX_DIR:-$HOME/phoenix-a}" && bun scripts/audit.ts');
    expect(SEEDS.secaudit).not.toContain("bun run audit");
    expect(parseFlow(SEED, "delivery.md", false)).toMatchObject({ trigger: "manual", machines: [], steps: { length: 4 } });
  });
});

describe("flow steps", () => {
  const cmds = (body: string) => parseSteps(body).map((s) => (s.shell ? `$${s.text}` : s.text));
  test("lists, numbers, checkboxes and plain lines are steps; titles, quotes and comments are not", () => {
    expect(cmds("# Title\n> note\n- one\n2. two\n- [ ] three\nfour\n\n<!-- a\n- hidden\n-->\n- $ npm test")).toEqual(["one", "two", "three", "four", "$npm test"]);
  });
  test("a command reaches the shell exactly as written", () => {
    expect(cmds("- $ echo `date`\n- `$ npm test`\n- `$ echo \\`date\\``")).toEqual(["$echo `date`", "$npm test", "$echo \\`date\\`"]);
  });
  test("a price or a variable in the text does not become a command", () => {
    expect(parseSteps("- $HOME must exist\n- costs $ 5").some((s) => s.shell)).toBe(false);
  });
});

describe("flows", () => {
  const flow = (head: string, body = "- step") => parseFlow(`---\n${head}\n---\n${body}`, "/x/f.md", false);
  test("an unknown trigger never runs by itself", () => {
    expect([flow("when: ticket-done").trigger, flow("when: whenever").trigger, flow("name: x").trigger]).toEqual(["ticket-done", "manual", "manual"]);
  });
  test("runs only on its computers, however the name is written", () => {
    const f = flow("machines: Casa, Work-PC");
    expect(["casa", "Work-PC", "work-pc", "other"].map((m) => flowRunsOn(f, m))).toEqual([true, true, true, false]);
    expect(flowRunsOn(flow("machines:"), "any")).toBe(true);
  });
  test("the prompt has the rules and the automatic ones of this computer, not the manual", () => {
    const all = [flow("name: Rule\nwhen: always", "Never push."), flow("name: Auto\nwhen: ticket-done", "- $ npm test"), flow("name: Hand\nwhen: manual"), flow("name: Away\nwhen: always\nmachines: other", "x")];
    const p = flowsPrompt(all, "here");
    expect(p).toContain("## Rule\nNever push.");
    expect(p).toContain('"Auto" (when a ticket is done: $ npm test)');
    expect(p).not.toMatch(/Hand|Away/);
    expect(flowsPrompt([] as Flow[], "here")).toBe("");
  });
});

describe("a project's own", () => {
  let cwd: string;
  beforeAll(() => {
    cwd = mkdtempSync(join(tmpdir(), "phx-own-"));
    for (const kind of ["agents", "flows"]) {
      mkdirSync(join(cwd, ".phoenix-a", kind), { recursive: true });
      writeFileSync(join(cwd, ".phoenix-a", kind, "zz-mine.md"), "---\nname: Mine\n---\ntext");
      writeFileSync(join(cwd, ".phoenix-a", kind, "notes.txt"), "not one");
    }
  });
  afterAll(() => rmSync(cwd, { recursive: true, force: true }));
  test("are found and marked as the project's", () => {
    for (const list of [loadAgents(cwd), loadFlows(cwd)]) expect(list.filter((x) => x.project).map((x) => x.name)).toEqual(["Mine"]);
  });
});
