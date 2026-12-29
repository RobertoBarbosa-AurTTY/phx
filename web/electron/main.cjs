// The window of phx-web. It only shows the site: scripts/phx-web starts the site and the engine before opening it.
const { app, BrowserWindow, Menu, session, shell } = require("electron");
const path = require("node:path");
const { startFocus } = require("./focus.cjs");

const url = process.env.PHX_WEB_URL || "http://localhost:3000";
const origin = new URL(url).origin;
const icon = path.join(__dirname, "icon.png");
// Set by `phx-web foco`, at start or later by a second launch; only closing the window ends it.
let focus = process.argv.includes("--foco");

const ours = (link) => URL.canParse(link) && new URL(link).origin === origin;
// The chat shows links written by a model: only web and mail links may leave the window, never file: or an app's own scheme.
const outside = (link) => {
  // In focus mode nothing leaves the window.
  if (!focus && URL.canParse(link) && ["http:", "https:", "mailto:"].includes(new URL(link).protocol)) void shell.openExternal(link);
};

const options = {
  width: 1280,
  height: 820,
  backgroundColor: "#0f1117", // --color-bg of globals.css, so opening does not flash white
  icon,
  webPreferences: { contextIsolation: true, sandbox: true, nodeIntegration: false },
};

// Never shown: it is here for the keys. The page gets each key first.
const menu = Menu.buildFromTemplate([
  { role: "editMenu" },
  {
    label: "Janela",
    submenu: [
      { role: "reload" },
      { role: "reload", accelerator: "F5" },
      { role: "toggleDevTools" },
      { role: "resetZoom" },
      { role: "zoomIn" },
      { role: "zoomIn", accelerator: "CommandOrControl+=" },
      { role: "zoomOut" },
      { role: "togglefullscreen", accelerator: "F11" },
      { role: "close" },
      { role: "quit", accelerator: "CommandOrControl+Q" },
    ],
  },
]);

app.on("web-contents-created", (_, page) => {
  page.setWindowOpenHandler(({ url: link }) => {
    if (ours(link) && !focus) return { action: "allow", overrideBrowserWindowOptions: options };
    outside(link);
    return { action: "deny" };
  });
  page.on("will-navigate", (e) => {
    if (ours(e.url)) return;
    e.preventDefault();
    outside(e.url);
  });
  // Electron has no right-click menu of its own. Where the page has one (the history), this event does not come.
  page.on("context-menu", (_, on) => {
    const items = [];
    if (on.isEditable) items.push({ role: "cut", label: "Recortar" });
    if (on.isEditable || on.selectionText) items.push({ role: "copy", label: "Copiar" });
    if (on.isEditable) items.push({ role: "paste", label: "Colar" });
    if (items.length) Menu.buildFromTemplate(items).popup();
  });
});
app.on("browser-window-created", (_, win) => win.setMenuBarVisibility(false));
app.on("window-all-closed", () => app.quit());

if (!app.requestSingleInstanceLock()) app.quit();
else {
  let win;
  app.on("second-instance", (_, argv) => {
    if (!win || win.isDestroyed()) return;
    if (!focus && argv.includes("--foco")) {
      focus = true;
      startFocus(win);
    }
    if (!ours(win.webContents.getURL())) void win.loadURL(url);
    if (win.isMinimized()) win.restore();
    win.show();
    win.focus();
  });
  void app.whenReady().then(() => {
    Menu.setApplicationMenu(menu);
    session.defaultSession.setPermissionRequestHandler((page, permission, answer, details) => {
      // The voice mode asks for the microphone, never the camera.
      const mic = permission === "media" && details.mediaTypes?.every((t) => t === "audio");
      answer(ours(page.getURL()) && (mic || ["clipboard-sanitized-write", "fullscreen"].includes(permission)));
    });
    win = new BrowserWindow(options);
    if (focus) startFocus(win);
    win.loadURL(url).catch((e) => console.error(`phx-web: ${e.message}`));
  });
}
