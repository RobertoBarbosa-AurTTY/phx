/** phx-web in its real window, with a fake claude (e2e/window.ts). `bun run test:window` */
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, test } from "bun:test";
import { chmodSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "playwright-core";
import { fakeLog, seedConversation, sentMessages } from "./harness.js";
import type { Finding } from "../src/lib/security.js";
import { buildReport } from "../src/lib/securityReport.js";
import { Window } from "./window.js";

const T = 30_000;
let w: Window;
let page: Page;
const box = () => page.getByRole("combobox", { name: "Message" });
const say = async (text: string) => {
  await box().fill(text);
  await box().press("Enter");
};
const button = (name: string | RegExp) => page.getByRole("button", { name, exact: typeof name === "string" });
const goTo = async (name: string) => {
  await page.getByRole("navigation", { name: "Phoenix A" }).getByRole("link", { name, exact: true }).click();
  await page.locator(`nav a[aria-current=page]:has-text("${name}")`).waitFor();
};
const until = async (check: () => boolean | Promise<boolean>, what: string) => {
  for (const end = Date.now() + 10_000; Date.now() < end; await Bun.sleep(50)) if (await check()) return;
  throw new Error(`timed out waiting for ${what}`);
};
const idle = () => page.getByRole("status").filter({ hasText: "esc stops" }).waitFor({ state: "detached" });

beforeAll(async () => {
  w = await Window.open((env) => {
    seedConversation(env, 2);
    mkdirSync(join(env.root, "other"));
    // The fake bspc of focus mode says what the test wrote.
    writeFileSync(join(env.root, "bin/bspc"), `#!/bin/sh\ncase "$*" in *fullscreen*) cat "${env.root}/full" ;; *) cat "${env.root}/desk" ;; esac 2>/dev/null; exit 0\n`);
    chmodSync(join(env.root, "bin/bspc"), 0o755);
  });
  page = w.page;
  await button(/old question 0/).waitFor({ timeout: 20_000 });
}, 90_000);
afterAll(() => w?.close(), T);
beforeEach(async () => {
  if (new URL(page.url()).pathname !== "/") await goTo("chat");
  await box().waitFor();
}, T);
afterEach(async () => {
  // Whatever the test left open: a dialog, a question, an answer.
  for (let i = 0; i < 3 && (await page.locator("dialog[open]").count()); i++) await page.keyboard.press("Escape");
  if (new URL(page.url()).pathname === "/") {
    if (await button("Deny").count()) await button("Deny").click();
    await box().fill("");
    await box().press("Escape");
    await idle();
    await say("/new");
    await page.getByRole("region", { name: "Conversation" }).waitFor({ state: "detached" });
  }
  expect(w.problems.splice(0)).toEqual([]);
}, T);

describe("the window", () => {
  // In a window of its own, asked from Electron's side: Playwright waits forever for a navigation that the window refuses.
  test("every response carries the hardening headers and no stack banner", async () => {
    // Fetched from the test (not the page) so refuse() does not apply to a plain GET of a page.
    const res = await fetch(w.url);
    expect(res.headers.get("x-content-type-options")).toBe("nosniff");
    expect(res.headers.get("x-frame-options")).toBe("SAMEORIGIN");
    expect(res.headers.get("content-security-policy")).toContain("frame-ancestors 'self'");
    expect(res.headers.get("x-powered-by")).toBeNull();
  });

  test("a cwd outside the open tabs is refused (no reading /etc through a parameter)", async () => {
    // No Origin/Sec-Fetch headers, so refuse() lets this plain request in: the folder confinement is what must stop it.
    const etc = await fetch(`${w.url}/api/architecture?cwd=${encodeURIComponent("/etc")}`);
    expect(etc.status).toBe(404);
    const root = await fetch(`${w.url}/api/architecture?cwd=${encodeURIComponent("/")}`);
    expect(root.status).toBe(404);
  });

  test("a link leaves for the browser, and the page stays", async () => {
    const app = await w.launch();
    try {
      await (await app.firstWindow()).getByRole("combobox", { name: "Message" }).waitFor();
      await app.evaluate(({ shell }) => {
        const opened: string[] = ((globalThis as any).opened = []);
        shell.openExternal = async (url: string) => void opened.push(url);
      });
      const opened = () => app.evaluate(() => (globalThis as any).opened as string[]);
      const inPage = (code: string) => app.evaluate(({ BrowserWindow }, c) => BrowserWindow.getAllWindows()[0]!.webContents.executeJavaScript(c, true), code);
      await inPage(`window.open("https://example.com/a"); 0`);
      await until(async () => (await opened()).length === 1, "the link to open");
      await inPage(`window.open("vscode://file/etc/passwd"); 0`); // another program's address
      await inPage(`location.href = "https://example.com/b"; 0`);
      await until(async () => (await opened()).length === 2, "the second link to open");
      await Bun.sleep(300);
      expect(await opened()).toEqual(["https://example.com/a", "https://example.com/b"]);
      expect(await inPage(`location.origin + !!document.querySelector("[role=combobox]")`)).toBe(`${w.url}true`);
      expect(await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().length)).toBe(1);
    } finally {
      await app.close();
    }
  }, T);

  test("the page may use the microphone, never the camera or the location", async () => {
    const media = (what: object) => page.evaluate((c) => navigator.mediaDevices.getUserMedia(c).then((s) => (s.getTracks().forEach((t) => t.stop()), "ok"), (e) => e.name), what);
    expect(await media({ audio: true })).toBe("ok");
    expect(await media({ video: true })).toBe("NotAllowedError");
    expect(await media({ audio: true, video: true })).toBe("NotAllowedError");
    expect(await page.evaluate(() => new Promise((done) => navigator.geolocation.getCurrentPosition(() => done("ok"), (e) => done(e.code))))).toBe(1);
    expect(await page.evaluate(() => typeof (globalThis as any).require + typeof (globalThis as any).process)).toBe("undefinedundefined");
    w.problems.length = 0; // Chromium writes the refusals in the console
  }, T);

  test("focus mode covers the page until it is alone and in fullscreen", async () => {
    const desk = (windows: number[], full: boolean, own: number) => {
      writeFileSync(join(w.env.root, "desk"), windows.map((n) => `${n}\n`).join(""));
      writeFileSync(join(w.env.root, "full"), full ? `${own}\n` : "");
    };
    const app = await w.launch("--foco");
    try {
      const focused = await app.firstWindow();
      const own = await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.getNativeWindowHandle().readUInt32LE(0));
      const curtain = focused.locator("#phx-foco");
      desk([own, 7], true, own);
      await curtain.filter({ hasText: "feche a outra janela" }).waitFor({ timeout: 15_000 });
      desk([own], true, own);
      await curtain.waitFor({ state: "detached" });
      desk([own, 7, 8], true, own);
      await curtain.filter({ hasText: "feche as outras 2 janelas" }).waitFor();
    } finally {
      await app.close();
    }
  }, T);
});

describe("chat", () => {
  test("a message goes out with Enter and is answered; Shift+Enter only breaks the line", async () => {
    await box().fill("line one");
    await box().press("Shift+Enter");
    await box().pressSequentially("line two");
    await box().press("Enter");
    await page.getByText("answer: line two").waitFor();
    expect(sentMessages(w.env).at(-1)).toBe("line one\nline two");
    expect(await box().inputValue()).toBe("");
  }, T);

  test("while it answers: the queue, taking one out of it, and Esc", async () => {
    await say("go on #forever");
    await page.getByText("esc stops").waitFor();
    await say("keep this");
    await say("drop this");
    const queue = page.getByRole("list", { name: "Queue" });
    await queue.getByText("drop this").waitFor();
    await queue.getByRole("listitem").filter({ hasText: "drop this" }).getByRole("button", { name: "Take it out of the queue" }).click();
    await queue.getByText("drop this").waitFor({ state: "detached" });
    await box().press("Escape");
    // Stopping holds the queue until the user sends it.
    await button("send now").click();
    await page.getByText("answer: keep this").waitFor();
    expect(sentMessages(w.env).slice(-2)).toEqual(["go on #forever", "keep this"]);
  }, T);

  test("the / menu finds a command and runs it", async () => {
    await box().pressSequentially("/hel");
    await page.getByRole("option", { name: /help/ }).waitFor();
    await box().press("Enter");
    await page.getByRole("dialog", { name: "Keyboard shortcuts" }).waitFor();
  }, T);

  test("the @ menu lists the files of the folder", async () => {
    writeFileSync(join(w.env.project, "invoice.ts"), "x");
    await box().pressSequentially("see @invo");
    await page.getByRole("listbox", { name: "Files" }).getByText("invoice.ts").waitFor();
    await box().press("Enter");
    expect(await box().inputValue()).toContain("@invoice.ts");
  }, T);
});

describe("permission", () => {
  const card = () => page.getByRole("alertdialog");
  const decisions = () => fakeLog(w.env).flatMap((e) => ("permission" in e ? [e.permission] : []));

  test("allowed and denied reach the agent", async () => {
    await say("list #perm");
    await card().getByText("Allow Bash?").waitFor();
    await button("Allow").click();
    await page.getByText("allowed", { exact: true }).waitFor();
    await say("list #perm");
    await card().waitFor();
    await button("Deny").click();
    await page.getByText("denied", { exact: true }).waitFor();
    expect(decisions().slice(-2)).toEqual(["allow", "deny"]);
  }, T);

  test("a dangerous command never offers 'always'", async () => {
    await say("list #perm");
    await button("Always allow Bash").waitFor();
    await button("Deny").click();
    await idle();
    await say("send #push");
    await card().getByText("git push").waitFor();
    expect(await card().getByText("asked every time").count()).toBe(1);
    expect(await button(/Always allow/).count()).toBe(0);
  }, T);
});

describe("around the chat", () => {
  test("history: search, open a conversation, archive it and bring it back", async () => {
    const old = button(/old question 0/);
    const search = page.getByRole("searchbox", { name: "Search all conversations" });
    await search.fill("nothing has this");
    await page.getByText("nothing found").waitFor();
    await search.fill("old answer 1");
    await old.waitFor();
    await search.fill("");
    await old.click();
    await page.getByRole("region", { name: "Conversation" }).getByText("old answer 1").waitFor();
    await old.click({ button: "right" });
    await page.getByRole("menuitem", { name: "Archive" }).click();
    await old.waitFor({ state: "detached" });
    await button(/1 archived/).click();
    await old.click({ button: "right" });
    await page.getByRole("menuitem", { name: "Unarchive" }).click();
    // The archive is empty: the history comes back, and archiving again stays in it.
    await page.getByText("HISTORY", { exact: true }).waitFor();
    await old.click({ button: "right" });
    await page.getByRole("menuitem", { name: "Archive" }).click();
    await button(/1 archived/).waitFor();
    await button(/1 archived/).click();
    await old.click({ button: "right" });
    await page.getByRole("menuitem", { name: "Unarchive" }).click();
    await page.getByText("HISTORY", { exact: true }).waitFor();
  }, T);

  test("tabs: a second folder, Alt+number and closing it", async () => {
    await button("New tab").click();
    const ask = page.getByRole("dialog").getByRole("textbox");
    await ask.fill(join(w.env.root, "other"));
    await ask.press("Enter");
    const tabs = page.getByRole("navigation", { name: "Tabs" });
    await tabs.locator("[aria-current]", { hasText: "other" }).waitFor();
    await page.keyboard.press("Alt+1");
    await tabs.locator("[aria-current]", { hasText: "project" }).waitFor();
    await tabs.getByText("other").hover();
    await button("Close other").click();
    await tabs.waitFor({ state: "detached" });
  }, T);

  test("shortcuts open and close what they say", async () => {
    for (const [key, title] of [["F1", "Keyboard shortcuts"], ["Control+d", /usage|uso/i], ["Control+h", /history|today/i]] as const) {
      await page.keyboard.press(key);
      await page.getByRole("dialog", { name: title }).waitFor();
      await page.keyboard.press("Escape");
      await page.locator("dialog[open]").waitFor({ state: "detached" });
    }
    await page.keyboard.press("Control+b");
    await page.locator("#sidebar").waitFor({ state: "hidden" });
    await page.keyboard.press("Control+b");
    await page.locator("#sidebar").waitFor();
    await page.keyboard.press("Control+k");
    expect(await box().inputValue()).toBe("/");
  }, T);

  test("tickets: a new one is written to disk and shows on the side", async () => {
    await say("/tickets");
    await page.getByRole("dialog").getByRole("button", { name: /new/i }).click();
    const title = page.getByRole("dialog").getByRole("textbox");
    await title.fill("Fix the invoice");
    await title.press("Enter");
    await until(async () => (await page.locator("#sidebar").getByText("Fix the invoice").count()) > 0, "the ticket on the side");
  }, T);
});

describe("the other pages", () => {
  test("learning: what is marked on a day is kept", async () => {
    await goTo("learning");
    await button("Ver o dia · 0/0").click();
    await page.getByRole("textbox", { name: "Nova atividade" }).fill("Read chapter 3");
    await page.getByRole("textbox", { name: "Nova atividade" }).press("Enter");
    const agenda = join(w.env.root, "study/agenda.md");
    await until(() => existsSync(agenda) && readFileSync(agenda, "utf8").includes("Read chapter 3"), "the activity on disk");
  }, T);

  test("books: the shelf opens without any book", async () => {
    await say("/library");
    await page.getByRole("heading", { name: "Biblioteca" }).waitFor();
  }, T);

  test("architecture: starts empty, takes parts, choices and a link, and undoes", async () => {
    const file = join(w.env.project, "docs/architecture.json");
    const saved = () => (existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : undefined);
    const card = (name: RegExp) => page.getByRole("button", { name });
    await goTo("architecture");
    await button("Start empty").click();
    await button("Web app").click();
    await page.getByRole("combobox", { name: "Language" }).selectOption("TypeScript");
    await page.getByRole("combobox", { name: "Architecture" }).selectOption("MVC");
    await button("Unit").click();
    await button("E2E").click();
    await page.getByRole("textbox", { name: "Spec of Web app" }).fill("Books a time.");
    await button("Database").click();
    await page.getByRole("combobox", { name: "Scaling" }).selectOption("other…");
    await page.getByRole("textbox", { name: "Scaling, in your words" }).fill("horizontal");
    await until(() => saved()?.cards[1]?.spec.scaling === "horizontal", "the choices on disk");
    expect(saved().cards[0]).toMatchObject({ kind: "web", spec: { language: "TypeScript", architecture: "MVC", tests: ["Unit", "E2E"] }, notes: "Books a time." });

    // From the handle of one card to the other.
    const handle = (await page.locator("[data-link-from=database]").boundingBox())!;
    const web = (await card(/^Web app, Web app/).boundingBox())!;
    await page.mouse.move(handle.x + 10, handle.y + 10);
    await page.mouse.down();
    await page.mouse.move(web.x + 50, web.y + 40, { steps: 8 });
    await page.mouse.up();
    await until(() => saved()?.links.length === 1, "the link on disk");

    // Dragged, and back with Ctrl+Z.
    const before = saved().cards[0];
    await page.mouse.move(web.x + 60, web.y + 40);
    await page.mouse.down();
    await page.mouse.move(web.x - 90, web.y - 60, { steps: 8 });
    await page.mouse.up();
    await until(() => saved().cards[0].x < before.x, "the card moved");
    await page.keyboard.press("Control+z");
    await until(() => saved().cards[0].x === before.x, "the card back");

    await page.keyboard.press("Escape"); // back to the project, still on the page
    await page.getByRole("region", { name: "To decide" }).getByText(/Horizontal in which way/).waitFor();
    expect(readFileSync(join(w.env.project, "docs/architecture.generated.md"), "utf8")).toContain("- Architecture: MVC");
    await button("Send to chat").click();
    await until(async () => (await box().inputValue()).includes("docs/architecture.generated.md"), "the request in the chat box");
    await say("go");
    await page.getByText("answer: go").waitFor();
    const argv: string[] = fakeLog(w.env).filter((e) => e.argv).at(-1)?.argv;
    expect(argv.join(" ")).toContain("The user decided the architecture of this project");
  }, T);

  test("architecture: what the agent writes shows by itself, marked as a suggestion", async () => {
    await goTo("architecture");
    const file = join(w.env.project, "docs/architecture.json");
    writeFileSync(file, JSON.stringify({ name: "Shop", cards: [{ id: "db", kind: "database", name: "Orders", x: 0, y: 0, spec: { engine: "MySQL" }, suggested: ["engine"] }] }));
    await page.evaluate(() => void window.dispatchEvent(new Event("focus")));
    await page.getByRole("button", { name: /^Orders, Database/ }).click();
    await page.getByText("1 suggested by the AI").waitFor();
    await button("keep all").click();
    await until(() => JSON.parse(readFileSync(file, "utf8")).cards[0].suggested.length === 0, "the suggestion kept");
  }, T);

  test("security: the report explains, sorts and takes the question to the chat", async () => {
    // The tools are not run: the page only draws what scripts/audit.ts sends, and the report is the engine's own.
    const hit = (file: string, line: number, rule: string, cwe: string): Finding => ({ scanner: "code", rule, severity: "medium", title: rule, where: `${file}:${line}`, file, line, evidence: "x", refs: [cwe], key: `${file}:${line}:${rule}`, confidence: "low", message: "The rule's words.", context: { from: line, lines: ["db.run(sql)"] } });
    const findings = [hit("a.test.ts", 1, "raw-query", "CWE-89"), hit("b.ts", 22, "path-join", "CWE-22"), hit("c.ts", 3, "path-join", "CWE-22")];
    const events = [{ t: "start", scanner: "code", label: "Code", finds: "", bin: "semgrep", version: "1", command: "semgrep --json /p" }, ...findings.map((finding) => ({ t: "finding", finding })), { t: "tool", scanner: "code", ms: 1, count: 3 }, { t: "report", report: buildReport("/p", findings) }, { t: "done", total: 3, high: 0, tools: 1 }];
    await page.route("**/api/security/audit", (r) => r.fulfill({ contentType: "application/x-ndjson", body: events.map((e) => `${JSON.stringify(e)}\n`).join("") }));
    await goTo("security");
    await button(/Run audit/).click();
    await page.getByRole("heading", { name: /Confirm in the code/ }).waitFor();
    await page.getByRole("heading", { name: /Look at last/ }).waitFor();
    const detail = page.getByRole("complementary", { name: "Finding" });
    await detail.getByRole("heading", { name: "File path built from a variable" }).waitFor(); // the first one opens by itself
    await button(/SQL built by joining text/).click();
    await detail.getByText("SQL injection").waitFor();
    await detail.getByText("a.test.ts:1").waitFor();
    await button("Review it in the chat").click();
    await until(async () => (await box().inputValue()).includes("a.test.ts:1 (raw-query)"), "the question in the chat box");
    await page.unroute("**/api/security/audit");
  }, T);

  test("security attack mode: shows what got in, the proof, and the held attacks", async () => {
    // The attacker is not run here: the page only draws what scripts/attack.ts streams.
    const ex = { method: "GET", path: "/api/architecture?cwd=/etc", reqHeaders: { Origin: "http://evil.example" }, status: 200, resHeaders: { "content-length": "20" }, resBody: '{"dir":"/etc"}', ms: 7 };
    const finding = { probe: "path-confinement", title: "A cwd parameter reaches folders outside the project", severity: "high", verdict: "vulnerable", impact: "read", cwe: ["CWE-22"], what: "The project routes should stay inside the projects area.", reading: "Accepted /etc. The route confines nothing.", proof: [ex] };
    const events = [
      { t: "target", base: "http://127.0.0.1:3000", mode: "local" },
      { t: "probe", id: "path-confinement", label: "Folder confinement", about: "x", impact: "read" },
      { t: "finding", finding },
      { t: "held", id: "command-injection", label: "Command execution through a parameter (timing)", impact: "rce", reason: "declared, not implemented yet" },
      { t: "done", total: 1, vulnerable: 1, probes: 1 },
    ];
    await page.route("**/api/security/attack", (r) => r.fulfill({ contentType: "application/x-ndjson", body: events.map((e) => `${JSON.stringify(e)}\n`).join("") }));
    await goTo("security");
    await button("Attack").click();
    await button(/Run attack/).click();
    const detail = page.getByRole("complementary", { name: "Finding" });
    await detail.getByText("Accepted /etc. The route confines nothing.").waitFor(); // the vulnerable finding opens by itself
    await detail.getByText(/curl .*cwd=/).waitFor(); // the proof, as a curl line
    await detail.getByText("→ 200 · 7ms").waitFor(); // the response behind it
    await page.getByText(/Command execution through a parameter/).waitFor(); // the held attack is listed, not hidden
    await page.unroute("**/api/security/attack");
  }, T);

  test("studio: the editor loads inside its frame", async () => {
    await goTo("studio");
    await page.frameLocator("iframe").getByText("Split Button").waitFor({ timeout: 20_000 });
  }, T);
});

describe("on every page", () => {
  const PAGES = ["chat", "learning", "architecture", "studio"];
  test("controls have a name, and no scrollbar shows", async () => {
    const bad: string[] = [];
    for (const name of PAGES) {
      await goTo(name);
      await Bun.sleep(500);
      bad.push(...(await page.evaluate((at) => {
        const seen = (e: Element) => e.checkVisibility() && !e.closest("[hidden]");
        const label = (e: Element) => e.getAttribute("aria-label") || e.getAttribute("aria-labelledby") || e.textContent?.trim() || e.getAttribute("title") || (e as HTMLInputElement).labels?.length || e.querySelector("img[alt]:not([alt=''])");
        const unnamed = [...document.querySelectorAll("button, a[href], input, textarea, select, [role=button]")].filter((e) => seen(e) && !label(e));
        const bars = [...document.querySelectorAll<HTMLElement>("*")].filter((e) => seen(e) && /auto|scroll/.test(getComputedStyle(e).overflowY) && e.offsetWidth - e.clientWidth - parseFloat(getComputedStyle(e).borderLeftWidth) - parseFloat(getComputedStyle(e).borderRightWidth) > 1);
        return [...unnamed.map((e) => `${at}: no name: ${e.outerHTML.slice(0, 120)}`), ...bars.map((e) => `${at}: scrollbar: ${e.outerHTML.slice(0, 120)}`)];
      }, name)));
    }
    expect(bad).toEqual([]);
  }, T);

  test("they look as approved", async () => {
    await say("send #push");
    await page.getByRole("alertdialog").waitFor();
    const moving = [page.locator("#sidebar"), page.locator("footer"), page.getByText(/^\d\d:\d\d$|· \d\d:\d\d/)];
    const compared = [await w.looksLike("permission", moving)];
    await button("Deny").click();
    await idle();
    await page.keyboard.press("F1");
    // Only the box: what is behind it has times that change.
    compared.push(await w.looksLike("help", [], page.getByRole("dialog", { name: "Keyboard shortcuts" })));
    await page.keyboard.press("Escape");
    await goTo("studio");
    await page.frameLocator("iframe").getByText("Split Button").waitFor();
    await Bun.sleep(1000);
    compared.push(await w.looksLike("studio"));
    if (compared.includes(false)) console.log("- screens NOT COMPARED: they were approved with another version of Electron");
  }, T);
});
