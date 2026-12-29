/**
 * Every check of phx, in one command: `bun run check`. Run it before saying that a change is done.
 * What passes takes one line; what fails shows its output. A part that is not installed here is
 * reported as not checked, never as passed. The pre-push hook (scripts/hooks) runs the same thing.
 */
import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { electronPath } from "../e2e/harness.js";

const ROOT = resolve(import.meta.dir, "..");
const BUN = process.execPath;

interface Check {
  name: string;
  cmd: string[];
  dir?: string;
  /** Run before it, when it returns a command. */
  first?: () => string[] | undefined;
  /** What must exist for it to run, and how to get it. */
  needs?: { ok: boolean; how: string };
}
const installed = (dir: string, how: string) => ({ ok: existsSync(join(ROOT, dir)), how });
const WEB = installed("web/node_modules", "cd web && bun install");
const STUDIO = installed("web/studio/node_modules", "cd web/studio && npm ci --ignore-scripts");
const TERMINAL = { ok: !!Bun.which("tmux") && !!Bun.which("python3"), how: "install tmux and python3" };

/** The types of the web's routes are made by Next (`next dev` does it too): a fresh clone does not have them yet. */
const routeTypes = () => (["types", "dev/types"].some((d) => existsSync(join(ROOT, "web/.next", d))) ? undefined : [BUN, "x", "next", "typegen"]);

/** The slowest end-to-end cases; the others go in a second process at the same time. A renamed case only changes sides. */
const SLOW = "typed while busy|typed faster|long chat open|esc stops|preload";
const e2e = (name: string, filter: string): Check => ({ name, cmd: [BUN, "test", "./e2e/flow.e2e.ts", "-t", filter], needs: TERMINAL });

const WINDOW = { ok: WEB.ok && TERMINAL.ok && existsSync(join(ROOT, "web/public/m3")) && existsSync(join(ROOT, "node_modules/playwright-core")) && !!electronPath() && !!Bun.which("Xvfb"), how: "bun install, here and in web; cd web && bun run studio:build; install electron, Xvfb and python3" };
/** The window in two halves, each with a site of its own. */
const CHAT = "^(the window|chat|permission) ";
const inWindow = (name: string, filter: string): Check => ({ name, cmd: [BUN, "test", "./e2e/window.e2e.ts", "-t", filter], needs: WINDOW });

/** One stage at a time: the end-to-end tests wait for a real screen, and fail for no reason on a computer that is too busy. */
const STAGES: Check[][] = [
  [
    { name: "types: phx", cmd: [BUN, "x", "tsc", "--noEmit"] },
    { name: "types: web", cmd: [BUN, "x", "tsc", "--noEmit", "--incremental", "false"], dir: "web", needs: WEB, first: routeTypes },
    { name: "types: studio", cmd: [BUN, "x", "tsc", "--noEmit", "--incremental", "false"], dir: "web/studio", needs: STUDIO },
    { name: "tests: phx, web and its engine, docs", cmd: [BUN, "test"], needs: WEB },
    { name: "tests: studio", cmd: [BUN, "x", "vitest", "run"], dir: "web/studio", needs: STUDIO },
    { name: "tests: knowledge", cmd: [join(ROOT, "knowledge/.venv/bin/python"), "-m", "unittest", "discover", "-s", "knowledge/tests"], needs: installed("knowledge/.venv/bin/python", "knowledge/setup.sh") },
  ],
  [e2e("terminal, end to end (1/2)", SLOW), e2e("terminal, end to end (2/2)", `^(?!.*(${SLOW}))`)],
  [inWindow("web in its window (1/2)", CHAT), inWindow("web in its window (2/2)", `^(?!${CHAT.slice(1)})`)],
];

const failed: string[] = [];
const skipped: string[] = [];
async function run(c: Check) {
  if (c.needs && !c.needs.ok) {
    skipped.push(c.name);
    return console.log(`- ${c.name}: NOT CHECKED (${c.needs.how})`);
  }
  const start = Date.now();
  const cwd = join(ROOT, c.dir ?? ".");
  const first = c.first?.();
  if (first) await Bun.spawn(first, { cwd, stdin: "ignore", stdout: "ignore", stderr: "ignore" }).exited; // if it fails, the check itself says what is missing
  const p = Bun.spawn(c.cmd, { cwd, stdin: "ignore", stdout: "pipe", stderr: "pipe" });
  const [out, err, code] = await Promise.all([new Response(p.stdout).text(), new Response(p.stderr).text(), p.exited]);
  const time = `${((Date.now() - start) / 1000).toFixed(1)} s`;
  if (code === 0) return console.log(`✓ ${c.name} · ${time}`);
  failed.push(c.name);
  const lines = `${out}\n${err}`.split("\n").filter((l) => l.trim() && !/^\((pass|skip)\)/.test(l));
  console.log(`✗ ${c.name} · ${time}\n${lines.slice(-80).map((l) => `    ${l}`).join("\n")}`);
}

for (const stage of STAGES) {
  if (!failed.length) await Promise.all(stage.map(run));
  else
    for (const c of stage) {
      skipped.push(c.name);
      console.log(`- ${c.name}: NOT CHECKED (fix the failures above first)`);
    }
}
console.log(
  failed.length ? `\nFAILED: ${failed.join(", ")}` : skipped.length ? `\nWhat ran is ok, but ${skipped.length} not checked: ${skipped.join(", ")}` : "\nAll ok.",
);
process.exit(failed.length ? 1 : 0);
