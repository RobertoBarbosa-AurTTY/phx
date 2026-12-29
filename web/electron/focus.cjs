// Focus mode of the window (`phx --foco`, bspwm only): phx-web is usable only while it is the one window
// bspwm manages, on any desktop, in fullscreen. Otherwise the page is blurred and takes no input.
// The terminal has the same rule in src/lib/focusMode.ts.
const { execFile } = require("node:child_process");

function lockReason(own, desk) {
  if (!desk) return "não consegui falar com o bspwm";
  if (!desk.windows.includes(own)) return "não achei a janela do phx";
  const others = desk.windows.length - 1;
  if (others) return others === 1 ? "feche a outra janela" : `feche as outras ${others} janelas`;
  if (!desk.fullscreen) return "volte o phx para a tela cheia";
  return undefined;
}

const bspc = (...args) =>
  new Promise((done) => {
    execFile("bspc", args, { timeout: 2000 }, (err, out) => {
      // Exit code 1 means "nothing matched"; any other failure means bspwm did not answer.
      if (err && err.code !== 1) return done(undefined);
      done(out.split("\n").filter(Boolean).map(Number));
    });
  });

async function readDesk(own) {
  const windows = await bspc("query", "-N", "-n", ".window");
  const full = await bspc("query", "-N", "-n", `${own}.window.fullscreen`);
  return windows && full ? { windows, fullscreen: full.length > 0 } : undefined;
}

// Runs in the page. A modal <dialog> sits in the top layer and leaves everything under it inert.
function curtain(reason) {
  let box = document.getElementById("phx-foco");
  if (!reason) return box?.remove();
  if (!box) {
    if (document.fullscreenElement) void document.exitFullscreen();
    for (const f of document.querySelectorAll("iframe")) f.contentWindow?.postMessage('{"event":"command","func":"pauseVideo","args":[]}', "*");
    box = document.createElement("dialog");
    box.id = "phx-foco";
    box.style.cssText =
      "position:fixed;inset:0;width:100vw;height:100vh;max-width:none;max-height:none;margin:0;border:0;display:flex;align-items:center;justify-content:center;background:rgba(15,17,23,.6);backdrop-filter:blur(28px);color:#fff;font:600 1.25rem system-ui,sans-serif";
    box.addEventListener("cancel", (e) => e.preventDefault());
    document.body.append(box);
    box.showModal();
  }
  box.textContent = `modo foco: ${reason}`;
}

function startFocus(win) {
  // On X11 the native handle is the window id bspwm knows.
  const own = win.getNativeWindowHandle().readUInt32LE(0);
  const page = win.webContents;
  let locked = true;
  let timer;
  page.on("before-input-event", (e, input) => {
    if (locked && !(input.control && input.key.toLowerCase() === "q")) e.preventDefault();
  });
  win.setFullScreen(true);
  const check = async () => {
    let desk = await readDesk(own);
    // Alone but out of fullscreen (a video leaving its own fullscreen does that): put it back.
    if (desk && desk.windows.length === 1 && desk.windows[0] === own && !desk.fullscreen) {
      await bspc("node", String(own), "-t", "fullscreen");
      desk = await readDesk(own);
    }
    if (win.isDestroyed()) return;
    const reason = lockReason(own, desk);
    locked = Boolean(reason);
    page.setAudioMuted(locked);
    // Every time, so a page that reloaded is covered again. Fails while the page is loading.
    await page.executeJavaScript(`(${curtain})(${JSON.stringify(reason ?? "")})`).catch(() => {});
    if (!win.isDestroyed()) timer = setTimeout(check, 500);
  };
  win.on("closed", () => clearTimeout(timer));
  void check();
}

module.exports = { lockReason, startFocus };
