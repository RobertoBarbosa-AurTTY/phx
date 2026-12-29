/**
 * phx-web as the user sees it: the real window (web/electron/main.cjs, with the system's Electron), the real site and
 * engine, and the fake `claude`. It is drawn on a screen of its own (Xvfb), so nothing opens on the user's.
 *
 * The site runs from a copy of web/: `next dev` rewrites files of its folder and takes a lock there, and the user's own
 * phx-web may be open. HOME, config, state and tickets are in the temp folder of e2e/harness.ts.
 */
import { cpSync, existsSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { join, resolve } from "node:path";
import { type ElectronApplication, type Locator, type Page, _electron } from "playwright-core";
import { type Env, electronPath, makeEnv, removeEnv } from "./harness.js";

const ROOT = resolve(import.meta.dir, "..");
const WEB = join(ROOT, "web");
const SCREENS = join(ROOT, "e2e/screens");

const freePort = () =>
  new Promise<number>((done) => {
    const s = createServer().listen(0, "127.0.0.1", () => {
      const { port } = s.address() as { port: number };
      s.close(() => done(port));
    });
  });

export class Window {
  page!: Page;
  app!: ElectronApplication;
  url = "";
  /** What the page wrote as an error, and what failed in it. */
  problems: string[] = [];
  private vars: Record<string, string> = {};
  private launches = 0;
  private procs: Bun.Subprocess[] = [];
  private constructor(readonly env: Env) {}

  static async open(prepare?: (env: Env) => void): Promise<Window> {
    const w = new Window(makeEnv("/var/tmp"));
    try {
      prepare?.(w.env);
      await w.start();
      return w;
    } catch (error) {
      const log = join(w.env.root, "next.log");
      const said = existsSync(log) ? readFileSync(log, "utf8").slice(-2000) : "";
      await w.close();
      throw new Error(`the window did not open: ${(error as Error).message}\n${said}`);
    }
  }

  private async start() {
    const { env } = this;
    const site = join(env.root, "web");
    // In the pre-push copy, public/m3 is a symlink too.
    cpSync(WEB, site, { recursive: true, dereference: true, filter: (f) => !/^\/(node_modules|studio|\.next|tsconfig\.tsbuildinfo)(\/|$)/.test(f.slice(WEB.length)) });
    // Links to the same files: quick, takes no room, and Next does not follow a symlink out of its folder.
    // In the pre-push copy the folder itself is a symlink: hence its real path.
    const modules = realpathSync(join(WEB, "node_modules"));
    if (Bun.spawnSync(["cp", "-al", modules, join(site, "node_modules")], { stderr: "ignore" }).exitCode) {
      rmSync(join(site, "node_modules"), { recursive: true, force: true }); // half linked: another disk
      cpSync(modules, join(site, "node_modules"), { recursive: true });
    }
    const { DEEPSEEK_API_KEY, SANDBASE_API_KEY, SANDBASE_API_KEY_B, WAYLAND_DISPLAY, ...rest } = process.env;
    const vars = {
      ...rest, HOME: env.home, XDG_CONFIG_HOME: env.config, XDG_STATE_HOME: join(env.root, "state"), XDG_CACHE_HOME: join(env.root, "cache"), XDG_DATA_HOME: join(env.root, "data"),
      CTUI_TICKETS: join(env.root, "tickets"), CTUI_STUDY: join(env.root, "study"), FAKE_LOG: env.log, PATH: `${join(env.root, "bin")}:${process.env.PATH}`,
      PHX_DIR: ROOT, PHX_CWD: env.project, PHX_WEB_SOCKET: join(env.root, "phx.sock"), NEXT_TELEMETRY_DISABLED: "1", TZ: "America/Sao_Paulo",
    } as Record<string, string>;
    const port = await freePort();
    this.url = `http://localhost:${port}`;
    const log = Bun.file(join(env.root, "next.log"));
    const next = Bun.spawn([process.execPath, "run", "dev", "-p", String(port)], { cwd: site, env: vars, stdin: "ignore", stdout: log, stderr: log, detached: true });
    this.procs.push(next);
    // Xvfb picks a free screen and writes its number.
    const screen = Bun.spawn(["Xvfb", "-displayfd", "1", "-screen", "0", "1280x820x24", "-nolisten", "tcp"], { stdin: "ignore", stdout: "pipe", stderr: "ignore" });
    this.procs.push(screen);
    const display = new TextDecoder().decode((await screen.stdout.getReader().read()).value).trim();
    for (const end = Date.now() + 40_000; ; await Bun.sleep(100)) {
      if (await fetch(this.url).then((r) => r.ok, () => false)) break;
      if (next.exitCode !== null || Date.now() > end) throw new Error("the site did not answer");
    }
    this.vars = { ...vars, DISPLAY: `:${display}`, PHX_WEB_URL: this.url };
    this.app = await this.launch();
    this.page = await this.app.firstWindow();
    this.page.setDefaultTimeout(10_000);
    this.page.on("pageerror", (e) => this.problems.push(e.message));
    this.page.on("console", (m) => m.type() === "error" && this.problems.push(m.text()));
  }

  /** One more window process on the same site; `args` as scripts/phx-web gives them. */
  launch(...args: string[]): Promise<ElectronApplication> {
    const data = `--user-data-dir=${join(this.env.root, `electron-${++this.launches}`)}`;
    // A pretend microphone and camera, so that what is refused is refused by the window.
    return _electron.launch({ executablePath: electronPath(), args: [data, "--use-fake-device-for-media-stream", join(this.env.root, "web/electron"), ...args], env: this.vars, timeout: 20_000 });
  }

  /**
   * Compares the page, or `part` of it, with the picture approved in e2e/screens. UPDATE_SCREENS=1 approves what is there now. The pictures
   * are of one version of Electron, which draws the letters: with another, there is nothing to compare (false).
   */
  async looksLike(name: string, hide: Locator[] = [], part?: Locator): Promise<boolean> {
    const file = join(SCREENS, `${name}.png`);
    const version = await this.app.evaluate(() => process.versions.electron);
    const now = join(this.env.root, `${name}.png`);
    await (part ?? this.page).screenshot({ path: now, animations: "disabled", caret: "hide", mask: hide, maskColor: "#333" });
    if (process.env.UPDATE_SCREENS) {
      mkdirSync(SCREENS, { recursive: true });
      cpSync(now, file);
      writeFileSync(join(SCREENS, "electron.txt"), `${version}\n`);
      return true;
    }
    if (!existsSync(file)) throw new Error(`there is no approved picture of ${name}: UPDATE_SCREENS=1 bun run test:window`);
    if (readFileSync(join(SCREENS, "electron.txt"), "utf8").trim() !== version) return false;
    const changed = await this.app.evaluate(({ nativeImage }, [a, b]) => {
      const [x, y] = [nativeImage.createFromPath(a!), nativeImage.createFromPath(b!)];
      if (x.getSize().width !== y.getSize().width || x.getSize().height !== y.getSize().height) return 1;
      const [p, q] = [x.toBitmap(), y.toBitmap()];
      let n = 0;
      for (let i = 0; i < p.length; i += 4) if (Math.abs(p[i]! - q[i]!) + Math.abs(p[i + 1]! - q[i + 1]!) + Math.abs(p[i + 2]! - q[i + 2]!) > 48) n++;
      return n / (p.length / 4);
    }, [file, now]);
    if (changed > 0.002) {
      const kept = join("/var/tmp", `phx-screen-${name}.png`);
      cpSync(now, kept);
      throw new Error(`${name} changed (${(changed * 100).toFixed(1)}% of it). Now: ${kept} · approved: ${file}. If it is meant: UPDATE_SCREENS=1 bun run test:window`);
    }
    return true;
  }

  async close() {
    await this.app?.close().catch(() => {});
    const engine = Bun.spawnSync(["pgrep", "-f", join(this.env.root, "phx.sock")]).stdout.toString().split("\n").filter(Boolean);
    for (const pid of engine) try { process.kill(Number(pid), "SIGKILL"); } catch {}
    for (const p of this.procs) {
      // Next starts children: the whole group goes.
      try { process.kill(-p.pid); } catch { p.kill(); }
      await p.exited;
    }
    removeEnv(this.env);
  }
}
