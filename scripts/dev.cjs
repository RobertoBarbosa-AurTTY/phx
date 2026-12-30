// phx live, for work on it: `node scripts/dev.cjs`. A change in ui/ shows at once; one in apps/ or crates/ is compiled
// and the window opens again (it asks first when there is an answer in the middle). A build that fails leaves the open
// window alone. Closing the window ends everything. `--log <file>` writes there instead of on the terminal.
const { spawn, spawnSync } = require("node:child_process");
const fs = require("node:fs");
const net = require("node:net");
const os = require("node:os");
const { join } = require("node:path");

const windows = process.platform === "win32";
const root = join(__dirname, "..");
const built = join(root, "target", "debug");
// Windows does not replace a program that is running: the window runs from a copy.
const live = join(root, "target", "live");
const name = windows ? "phx-desktop.exe" : "phx-desktop";
const exe = join(live, name);
const lock = join(live, "dev.pid");

const args = process.argv.slice(2);
const at = args.indexOf("--log");
const file = at < 0 ? undefined : args.splice(at, 2)[1];
const out = file && fs.openSync(file, "a");
const stdio = out === undefined ? "inherit" : ["ignore", out, out];
const log = (text) => {
  const line = `[phx-dev ${new Date().toLocaleTimeString()}] ${text}\n`;
  out === undefined ? process.stdout.write(line) : fs.writeSync(out, line);
};
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
let vite, app, timer, building = false, again = false, ending = false;

const running = (child) => child && child.exitCode === null && child.signalCode === null;

function end(code) {
  if (ending) return;
  ending = true;
  if (running(vite)) vite.kill();
  fs.rmSync(lock, { force: true });
  process.exitCode = code;
  setTimeout(() => process.exit(code), 300);
}

const portOpen = () => new Promise((done) => {
  const socket = net.connect(1420, "127.0.0.1");
  socket.once("connect", () => { socket.destroy(); done(true); });
  socket.once("error", () => done(false));
});

const cargo = () => new Promise((done) => {
  const jobs = String(Math.max(1, Math.min(8, os.cpus().length - 2)));
  const build = ["build", "--locked", "-p", "phx-desktop", "--no-default-features", "-j", jobs];
  spawn("cargo", build, { cwd: root, stdio, windowsHide: true }).once("error", () => done(false)).once("exit", (code) => done(code === 0));
});

/** As the X of the window does, so that phx may ask about an answer in the middle. */
async function closeWindow() {
  const old = app;
  app = undefined;
  if (!running(old)) return;
  const gone = new Promise((done) => old.once("exit", done));
  if (windows) spawnSync("taskkill", ["/PID", String(old.pid)], { windowsHide: true });
  else old.kill();
  await gone;
}

function openWindow() {
  fs.mkdirSync(live, { recursive: true });
  for (const file of [name, "WebView2Loader.dll"]) {
    if (fs.existsSync(join(built, file))) fs.copyFileSync(join(built, file), join(live, file));
  }
  const child = spawn(exe, args, { cwd: os.homedir(), stdio });
  app = child;
  child.once("error", (why) => { log(why.message); end(1); });
  child.once("exit", (code, signal) => {
    if (app === child) { log(`window closed (${signal ?? code})`); end(code ?? 1); }
  });
}

async function rebuild() {
  if (building) { again = true; return; }
  building = true;
  do {
    again = false;
    log("building...");
    const ok = await cargo();
    if (ending) return;
    if (again) continue;
    if (!ok) { log("the build FAILED: the open window stays"); continue; }
    await closeWindow();
    if (ending) return;
    openWindow();
    log("window open");
  } while (again);
  building = false;
}

function alreadyRunning() {
  try {
    process.kill(Number(fs.readFileSync(lock, "utf8")), 0);
    return true;
  } catch {
    return false;
  }
}

async function main() {
  if (await portOpen()) {
    // The second start of phx only brings the open window to the front.
    if (alreadyRunning() && fs.existsSync(exe)) return void spawn(exe, args, { cwd: os.homedir(), stdio });
    log("port 1420 is in use by another program");
    process.exit(1);
  }
  fs.mkdirSync(live, { recursive: true });
  fs.writeFileSync(lock, String(process.pid));
  if (file) fs.truncateSync(file);
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
    process.on(signal, async () => { await closeWindow(); end(0); });
  }
  vite = spawn(process.execPath, ["node_modules/vite/bin/vite.js"], { cwd: join(root, "ui"), stdio, windowsHide: true });
  vite.once("exit", () => { if (!ending) { log("Vite stopped"); end(1); } });
  while (!ending && !(await portOpen())) await sleep(200);
  if (ending) return;
  for (const folder of ["apps", "crates"]) {
    fs.watch(join(root, folder), { recursive: true }, (_, file) => {
      // gen/ is written by the build itself, and Windows reports a folder when something inside it changes.
      if (!file || !/\.(rs|toml|md|js|lua|json|png|ico|rgba)$/.test(file) || /(^|[\\/])gen[\\/]/.test(file)) return;
      clearTimeout(timer);
      timer = setTimeout(() => { log(`changed: ${join(folder, file)}`); rebuild(); }, 400);
    });
  }
  await rebuild();
}
main();
