import { afterEach, beforeEach, expect, test } from "bun:test";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { updateFromGitAsync } from "./restart.js";

// A computer (`here`) that pulls what another one (`there`) pushed. The dependency is a folder of the repo: no network.
let dir: string, here: string, there: string;
const run = (cwd: string, cmd: string, ...args: string[]) => execFileSync(cmd, args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
const git = (cwd: string, ...args: string[]) => run(cwd, "git", "-c", "user.name=t", "-c", "user.email=t@t", ...args).trim();
const write = (root: string, file: string, text: string) => {
  mkdirSync(join(root, file, ".."), { recursive: true });
  writeFileSync(join(root, file), text);
};
const push = () => (git(there, "add", "-A"), git(there, "commit", "-qm", "x"), git(there, "push", "-q", "origin", "HEAD:main"));
const update = () => updateFromGitAsync(() => {}, here, ["app.ts"]);
const pkg = (dependencies: object) => JSON.stringify({ name: "x", version: "1.0.0", dependencies });
/** Adds the dependency on the other computer, with its lockfile. */
const addDependency = () => {
  write(there, "dep/package.json", JSON.stringify({ name: "dep", version: "1.0.0", main: "index.js" }));
  write(there, "dep/index.js", "module.exports = 1;\n");
  write(there, "package.json", pkg({ dep: "file:./dep" }));
  run(there, process.execPath, "install");
};
const installed = () => existsSync(join(here, "node_modules/dep/index.js"));

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), "phx-restart-"));
  here = join(dir, "here");
  there = join(dir, "there");
  git(dir, "init", "-q", "--bare", "-b", "main", "origin.git");
  git(dir, "clone", "-q", "origin.git", "there");
  write(there, ".gitignore", "node_modules\n");
  write(there, "package.json", pkg({}));
  write(there, "app.ts", "console.log(1);\n");
  write(there, "notes.txt", "a\n");
  push();
  git(dir, "clone", "-q", "-b", "main", "origin.git", "here");
});
afterEach(() => rmSync(dir, { recursive: true, force: true }));

test("installs a dependency that came with the update", async () => {
  addDependency();
  write(there, "app.ts", 'import dep from "dep";\nconsole.log(dep);\n');
  push();
  expect(await update()).toBe("updated from git");
  expect(installed()).toBe(true);
}, 20_000);

test("installs what is missing after a pull made by hand", async () => {
  addDependency();
  push();
  git(here, "pull", "-q");
  expect(await update()).toBe("already on the latest version");
  expect(installed()).toBe(true);
}, 20_000);

test("an update that does not build is undone, and uncommitted work stays", async () => {
  const before = git(here, "rev-parse", "HEAD");
  write(here, "notes.txt", "not committed\n");
  write(there, "app.ts", 'import "./missing";\n');
  push();
  expect(await update()).toMatch(/^update does not build \(.*missing.*\); went back to the previous version$/);
  expect(git(here, "rev-parse", "HEAD")).toBe(before);
  expect(readFileSync(join(here, "notes.txt"), "utf8")).toBe("not committed\n");
}, 20_000);

test("dependencies that do not install undo the update", async () => {
  const before = git(here, "rev-parse", "HEAD");
  addDependency();
  // The lockfile no longer matches package.json.
  write(there, "package.json", pkg({ dep: "file:./dep", other: "file:./other" }));
  push();
  expect(await update()).toMatch(/dependencies were not installed \(.+\); went back to the previous version$/);
  expect(git(here, "rev-parse", "HEAD")).toBe(before);
}, 20_000);
