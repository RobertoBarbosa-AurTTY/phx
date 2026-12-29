/**
 * Focus mode (`phx --foco`, bspwm only): phx is usable only while it is the one window bspwm
 * manages (on any desktop or monitor) and it is fullscreen. Anything else locks it, and so does
 * not being able to ask bspwm.
 */
import { execFile, execFileSync } from "node:child_process";

export const FOCUS_FLAG = "--foco";
export const FOCUS = process.argv.includes(FOCUS_FLAG);

export interface Desk {
  /** Every window bspwm manages. */
  windows: number[];
  /** Whether phx's own window is fullscreen. */
  fullscreen: boolean;
}

/** Why phx is locked, or undefined when it can be used. */
export function lockReason(own: number, desk: Desk | undefined): string | undefined {
  if (!desk) return "não consegui falar com o bspwm";
  if (!desk.windows.includes(own)) return "não achei a janela do phx";
  const others = desk.windows.length - 1;
  if (others) return others === 1 ? "feche a outra janela" : `feche as outras ${others} janelas`;
  if (!desk.fullscreen) return "volte o phx para a tela cheia";
  return undefined;
}

const query = (selector: string) =>
  new Promise<number[] | undefined>((done) => {
    execFile("bspc", ["query", "-N", "-n", selector], { timeout: 2000 }, (err, out) => {
      // Exit code 1 means "nothing matched"; any other failure means bspwm did not answer.
      if (err && err.code !== 1) return done(undefined);
      done(out.split("\n").filter(Boolean).map(Number));
    });
  });

export async function readDesk(own: number): Promise<Desk | undefined> {
  const windows = await query(".window");
  const full = await query(`${own}.window.fullscreen`);
  return windows && full ? { windows, fullscreen: full.length > 0 } : undefined;
}

/** Puts phx's window in fullscreen (and back to tiled on exit). Throws outside bspwm. */
export function enterFocusWindow(): void {
  const own = Number(process.env.WINDOWID);
  if (!own) throw new Error("the terminal did not set WINDOWID");
  const state = (s: string) => execFileSync("bspc", ["node", String(own), "-t", s], { stdio: "ignore", timeout: 2000 });
  // bspc fails when the window already is in that state, so ask before changing it.
  const isFull = () => {
    try {
      execFileSync("bspc", ["query", "-N", "-n", `${own}.window.fullscreen`], { stdio: "ignore", timeout: 2000 });
      return true;
    } catch {
      return false;
    }
  };
  execFileSync("bspc", ["query", "-N", "-n", `${own}.window`], { stdio: "ignore", timeout: 2000 });
  if (isFull()) return;
  state("fullscreen");
  process.on("exit", () => {
    try {
      state("tiled");
    } catch {
      // the window may already be gone
    }
  });
}
