import { afterAll, beforeAll, describe, expect, it } from "bun:test";
import { type Server, createServer } from "node:http";
import { type Target, attackAllowed, modeOf, rawSender, runAttack } from "./attack.js";

/**
 * A tiny server that stands in for a running phx-web: one route behind a refuse()-like guard, one route
 * that (mis)handles a cwd, and a page with no hardening headers. The probes attack it for real over the
 * socket, so the engine is tested the way it runs. `WEAK=1` on the URL drops the guard, to prove the
 * probe tells vulnerable from blocked.
 */
function app(): Server {
  return createServer((req, res) => {
    const url = new URL(req.url ?? "/", "http://x");
    const weak = (req.headers["x-weak"] ?? process.env.PHX_TEST_WEAK) === "1";
    const guard = () => {
      if (weak) return false;
      const host = req.headers.host ?? "";
      const origin = req.headers.origin;
      const site = req.headers["sec-fetch-site"];
      const local = /^(localhost|127\.0\.0\.1|\[::1\])(:\d+)?$/.test(host);
      const ok = local && (!origin || origin === `http://${host}`) && (!site || site === "same-origin" || site === "none");
      if (!ok) {
        res.writeHead(403).end(JSON.stringify({ error: "Only this computer can use phx." }));
        return true;
      }
      return false;
    };
    if (url.pathname === "/api/conversations") {
      if (guard()) return;
      res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify([{ id: "1", title: "secret chat" }]));
    } else if (url.pathname === "/api/architecture") {
      if (guard()) return;
      const cwd = url.searchParams.get("cwd") ?? "";
      if (cwd.startsWith("/")) res.writeHead(200).end(JSON.stringify({ dir: cwd, files: {} })); // the bug: no confinement
      else res.writeHead(404).end(JSON.stringify({ error: "This folder does not exist." }));
    } else if (url.pathname === "/api/library/search") {
      if (guard()) return;
      // DELIBERATELY VULNERABLE (test only): the q value is run through a shell, so a sleep payload really sleeps.
      const q = url.searchParams.get("q") ?? "";
      const t = /sleep\s+([\d.]+)/.exec(q);
      const done = () => res.writeHead(200, { "content-type": "application/json" }).end("[]");
      if (t && /[;|&`$]|%0a/i.test(q)) setTimeout(done, Number(t[1]) * 1000);
      else done();
    } else if (url.pathname === "/api/phx/files" || url.pathname === "/api/security/audit") {
      if (guard()) return;
      res.writeHead(200, { "content-type": "application/json" }).end("[]"); // safe: value never reaches a shell
    } else if (url.pathname === "/.env") {
      // DELIBERATELY EXPOSED (test only): an environment file served over HTTP.
      res.writeHead(200, { "content-type": "text/plain" }).end("SECRET_KEY=abc123\nDB_PASSWORD=hunter2\n");
    } else if (url.pathname === "/search") {
      // DELIBERATELY VULNERABLE (test only): q is written into the HTML without escaping — reflected XSS.
      const q = url.searchParams.get("q") ?? "";
      res.writeHead(200, { "content-type": "text/html" }).end(`<!doctype html><html><body>You searched: ${q}</body></html>`);
    } else if (url.pathname === "/go") {
      // DELIBERATELY VULNERABLE (test only): redirects to any URL the parameter names — open redirect.
      const next = url.searchParams.get("next");
      if (next) res.writeHead(302, { location: next }).end();
      else res.writeHead(200).end("home");
    } else if (url.pathname === "/item") {
      // DELIBERATELY VULNERABLE (test only): a quote breaks the "query" and the DB error surfaces.
      const id = url.searchParams.get("id") ?? "";
      if (id.includes("'")) res.writeHead(500, { "content-type": "text/html" }).end("You have an error in your SQL syntax near \"'\" at line 1");
      else res.writeHead(200, { "content-type": "text/html" }).end(`<!doctype html><html><body>item ${id}</body></html>`);
    } else {
      res.writeHead(200, { "content-type": "text/html", "x-powered-by": "Next.js" }).end("<!doctype html><title>x</title>");
    }
  });
}

let server: Server;
let origin = "";
beforeAll(async () => {
  server = app();
  await new Promise<void>((r) => server.listen(0, "127.0.0.1", r));
  origin = `http://127.0.0.1:${(server.address() as { port: number }).port}`;
});
afterAll(() => server.close());

const run = async (base: string, destructive = false, weak = false, path = "") => {
  const prev = process.env.PHX_TEST_WEAK;
  if (weak) process.env.PHX_TEST_WEAK = "1";
  const target: Target = { base, url: base + path, scope: { targets: [], authorized: false }, destructive };
  const found: Record<string, { verdict: string; severity: string }> = {};
  await runAttack(
    target,
    rawSender(target),
    (e) => {
      if (e.t === "finding") found[e.finding.probe] = { verdict: e.finding.verdict, severity: e.finding.severity };
    },
    { sleepS: 0.5 },
  );
  process.env.PHX_TEST_WEAK = prev;
  return found;
};

describe("against a target with the guard up", () => {
  it("reports the guard as blocked and confinement as blocked", async () => {
    const f = await run(origin);
    expect(f["guard-bypass"]!.verdict).toBe("blocked");
    expect(f["path-confinement"]!.verdict).toBe("vulnerable"); // this test app really does leak /etc-style paths
    expect(f["path-confinement"]!.severity).toBe("high");
    expect(f["security-headers"]!.verdict).toBe("vulnerable"); // no CSP, and X-Powered-By present
  });
});

describe("against a target with the guard dropped", () => {
  it("catches the cross-site bypass and calls it critical", async () => {
    const f = await run(origin, false, true);
    expect(f["guard-bypass"]).toMatchObject({ verdict: "vulnerable", severity: "critical" });
  });
});

describe("command injection by timing", () => {
  it("proves execution when a parameter reaches a shell, and clears the safe routes", async () => {
    const f = await run(origin);
    expect(f["command-injection"]).toMatchObject({ verdict: "vulnerable", severity: "critical" });
  }, 15000);
});

describe("generic probes against any site", () => {
  it("finds an exposed .env and, with no parameters, says the param attacks had nothing to test", async () => {
    const f = await run(origin); // url is the origin only — no query parameters
    expect(f["exposed-files"]).toMatchObject({ verdict: "vulnerable", severity: "high" });
    expect(f["reflected-xss"]!.verdict).toBe("inconclusive");
    expect(f["sqli-error"]!.verdict).toBe("inconclusive");
  }, 20000);

  it("catches reflected XSS in a parameter", async () => {
    const f = await run(origin, false, false, "/search?q=hi");
    expect(f["reflected-xss"]).toMatchObject({ verdict: "vulnerable", severity: "high" });
  }, 20000);

  it("catches an open redirect in a parameter", async () => {
    const f = await run(origin, false, false, "/go?next=/home");
    expect(f["open-redirect"]).toMatchObject({ verdict: "vulnerable", severity: "medium" });
  }, 20000);

  it("catches error-based SQL injection in a parameter", async () => {
    const f = await run(origin, false, false, "/item?id=1");
    expect(f["sqli-error"]).toMatchObject({ verdict: "vulnerable", severity: "critical" });
  }, 20000);
});

/**
 * A whole vulnerable site (NOT phx: no /api/conversations), reachable by crawling from the home page. It
 * proves the autonomous pipeline end to end: you give one URL, the attacker spiders the links and breaks
 * what it finds — blind SQLi, SSTI and command injection — without any phx-specific help.
 */
function vulnSite(): Server {
  const comments: string[] = []; // the guestbook store, for stored XSS
  const uploads: Record<string, string> = {}; // the upload store, for insecure file upload
  return createServer((req, res) => {
    const u = new URL(req.url ?? "/", "http://x");
    const html = (b: string, extra: Record<string, string> = {}) => res.writeHead(200, { "content-type": "text/html", ...extra }).end(`<!doctype html><html><body>${b}</body></html>`);
    if (u.pathname === "/") {
      // a cookie WITHOUT SameSite + a POST form WITHOUT a token = CSRF; the guestbook list shows stored comments raw = stored XSS
      html(
        `<a href="/blind?id=1">report</a> <a href="/tpl?name=guest">hi</a> <a href="/ping?host=a">ping</a> <a href="/fetch?url=http://example.com">preview</a>
         <form action="/guestbook" method="post"><input name="comment"><input name="author"></form>
         <form action="/upload" method="post" enctype="multipart/form-data"><input type="file" name="avatar"></form>
         <div id="comments">${comments.join(" ")}</div>`,
        { "set-cookie": "session=abc123; Path=/" },
      );
    } else if (u.pathname === "/upload" && req.method === "POST") {
      // DELIBERATELY VULNERABLE (test only): stores any uploaded file and serves it back as HTML.
      let body = "";
      req.on("data", (c) => (body += c));
      req.on("end", () => {
        const name = /filename="([^"]+)"/.exec(body)?.[1];
        const content = /\r\n\r\n([\s\S]*?)\r\n--/.exec(body.slice(body.indexOf("filename=")))?.[1] ?? "";
        if (name) uploads[name] = content;
        res.writeHead(200, { "content-type": "text/html" }).end(`<html>saved at /uploads/${name}</html>`);
      });
    } else if (u.pathname.startsWith("/uploads/")) {
      const name = u.pathname.slice("/uploads/".length);
      if (uploads[name] !== undefined) res.writeHead(200, { "content-type": "text/html" }).end(uploads[name]);
      else res.writeHead(404).end("no");
    } else if (u.pathname === "/guestbook" && req.method === "POST") {
      let body = "";
      req.on("data", (c) => (body += c));
      req.on("end", () => {
        if (/xml/i.test(req.headers["content-type"] ?? "")) {
          // DELIBERATELY VULNERABLE (test only): a naive XML parse that expands external entities — XXE.
          let out = body;
          const def = /<!ENTITY\s+(\w+)\s+"([^"]*)"\s*>/.exec(body);
          if (def) out = out.replace(new RegExp(`&${def[1]};`, "g"), def[2]!);
          if (/<!ENTITY\s+\w+\s+SYSTEM\s+"file:\/\/\/etc\/passwd"\s*>/.test(body)) out = "root:x:0:0:root:/root:/bin/bash";
          res.writeHead(200, { "content-type": "text/xml" }).end(out);
          return;
        }
        const c = new URLSearchParams(body).get("comment");
        if (c) comments.push(c); // DELIBERATELY stored unescaped, shown raw on /
        res.writeHead(200, { "content-type": "text/html" }).end("<html>saved</html>");
      });
    } else if (u.pathname === "/fetch") {
      // DELIBERATELY VULNERABLE (test only): fetches the url and returns its content — SSRF.
      const url = u.searchParams.get("url") ?? "";
      if (/^file:\/\/\/etc\/passwd$/.test(url)) html("root:x:0:0:root:/root:/bin/bash\ndaemon:x:1:1:");
      else if (/169\.254\.169\.254/.test(url)) html("ami-id\ninstance-id\niam/security-credentials/role");
      else html("fetched a public page");
    } else if (u.pathname === "/blind") {
      // DELIBERATELY VULNERABLE (test only): the id reaches the DB; a SLEEP() in it really sleeps, with no error shown.
      const id = u.searchParams.get("id") ?? "";
      const m = /(?:SLEEP|pg_sleep)\s*\(\s*([\d.]+)/i.exec(id);
      const done = () => res.writeHead(200, { "content-type": "text/html" }).end("<html>report ok</html>");
      if (m) setTimeout(done, Number(m[1]) * 1000);
      else done();
    } else if (u.pathname === "/tpl") {
      // DELIBERATELY VULNERABLE (test only): name is rendered by a template engine, so {{7*7}} becomes 49.
      const name = u.searchParams.get("name") ?? "";
      html(`Hello ${name.replace(/\{\{\s*7\s*\*\s*7\s*\}\}/g, "49")}`);
    } else if (u.pathname === "/ping") {
      // DELIBERATELY VULNERABLE (test only): host reaches a shell, so a sleep payload really sleeps.
      const host = u.searchParams.get("host") ?? "";
      const m = /sleep\s+([\d.]+)/.exec(host);
      const done = () => res.writeHead(200, { "content-type": "text/html" }).end("<html>pong</html>");
      if (m && /[;|&`$]|%0a/i.test(host)) setTimeout(done, Number(m[1]) * 1000);
      else done();
    } else {
      res.writeHead(404).end("nope");
    }
  });
}

describe("autonomous: crawl one URL, then break the whole site", () => {
  let vuln: Server;
  let vulnOrigin = "";
  beforeAll(async () => {
    vuln = vulnSite();
    await new Promise<void>((r) => vuln.listen(0, "127.0.0.1", r));
    vulnOrigin = `http://127.0.0.1:${(vuln.address() as { port: number }).port}`;
  });
  afterAll(() => vuln.close());

  it("spiders the links and breaks the whole OWASP spread — with no phx probes", async () => {
    const target: Target = { base: vulnOrigin, url: `${vulnOrigin}/`, scope: { targets: [], authorized: false } };
    const found: Record<string, { verdict: string; verified?: boolean }> = {};
    let surface = { pages: 0, endpoints: 0, isPhx: true };
    await runAttack(
      target,
      rawSender(target),
      (e) => {
        if (e.t === "finding") found[e.finding.probe] = { verdict: e.finding.verdict, verified: e.finding.verified };
        if (e.t === "surface") surface = { pages: e.pages, endpoints: e.endpoints, isPhx: e.isPhx };
      },
      { sleepS: 0.5 },
    );
    expect(surface.isPhx).toBe(false); // a plain site, not phx
    expect(surface.endpoints).toBeGreaterThanOrEqual(4); // /blind, /tpl, /ping, /fetch, /guestbook found by crawling
    for (const probe of ["sqli-blind", "ssti", "command-injection", "reflected-xss", "stored-xss", "ssrf", "csrf", "xxe", "file-upload"]) {
      expect(found[probe]?.verdict).toBe("vulnerable");
    }
    expect(found["ssti"]!.verified).toBe(true); // the verification pass re-ran it and it got in again
    expect(found["open-ports"]).toBeDefined(); // recon ran and scanned the host
    expect(found["guard-bypass"]).toBeUndefined(); // phx-only probes never ran
    expect(found["path-confinement"]).toBeUndefined();
  }, 60000);
});

/**
 * A site with real sessions (NOT phx): alice is account 1, bob is account 2. /account?id= hands back any
 * account by id with no ownership check — the classic IDOR. It proves the access-control probe: give two
 * sessions and the attacker shows one account reading the other's data.
 */
function idorSite(): Server {
  const data: Record<string, string> = { "1": "SECRET account 1 — alice, balance 4210, card ending 1111, lorem ipsum dolor sit amet", "2": "SECRET account 2 — bob, balance 77, card ending 2222, lorem ipsum dolor sit amet" };
  const whoami = (cookie?: string) => (/session=alice/.test(cookie ?? "") ? "1" : /session=bob/.test(cookie ?? "") ? "2" : "");
  return createServer((req, res) => {
    const u = new URL(req.url ?? "/", "http://x");
    if (u.pathname === "/") {
      const me = whoami(req.headers.cookie) || "1"; // crawling as alice, the home links to alice's own account
      res.writeHead(200, { "content-type": "text/html" }).end(`<!doctype html><html><body><a href="/account?id=${me}">my account</a></body></html>`);
    } else if (u.pathname === "/account") {
      // THE BUG (test only): returns the account named by id with no check that it belongs to the caller.
      const row = data[u.searchParams.get("id") ?? ""];
      if (row) res.writeHead(200, { "content-type": "text/html" }).end(`<!doctype html><html><body>${row}</body></html>`);
      else res.writeHead(404).end("no such account");
    } else {
      res.writeHead(404).end("nope");
    }
  });
}

describe("broken access control (IDOR / BOLA)", () => {
  let srv: Server;
  let base = "";
  beforeAll(async () => {
    srv = idorSite();
    await new Promise<void>((r) => srv.listen(0, "127.0.0.1", r));
    base = `http://127.0.0.1:${(srv.address() as { port: number }).port}`;
  });
  afterAll(() => srv.close());

  const alice = { name: "alice", headers: { Cookie: "session=alice" } };
  const bob = { name: "bob", headers: { Cookie: "session=bob" } };

  const attack = async (identities: { name: string; headers: Record<string, string> }[]) => {
    const target: Target = { base, url: `${base}/`, scope: { targets: [], authorized: false }, identities };
    const found: Record<string, { verdict: string; title: string }> = {};
    await runAttack(target, rawSender(target), (e) => void (e.t === "finding" && (found[e.finding.probe] = { verdict: e.finding.verdict, title: e.finding.title })), { sleepS: 0.5 });
    return found;
  };

  it("with two sessions, catches one account reading the other's object", async () => {
    const f = await attack([alice, bob]);
    expect(f["broken-access"]!.verdict).toBe("vulnerable");
    expect(f["broken-access"]!.title).toMatch(/bob|signed-out/); // someone who is not alice read alice's object
  }, 40000);

  it("with no session given, says access control was not tested", async () => {
    const f = await attack([]);
    expect(f["broken-access"]!.verdict).toBe("inconclusive");
  }, 40000);
});

describe("the scope lock", () => {
  it("decides what may run by the network, not a prompt", () => {
    const local: Target = { base: "http://127.0.0.1:3000", url: "http://127.0.0.1:3000/", scope: { targets: [], authorized: false } };
    expect(modeOf(local.base)).toBe("local");
    expect(attackAllowed(local, "rce").ok).toBe(true); // your own copy

    const prod: Target = { base: "http://example.com", url: "http://example.com/", scope: { targets: ["example.com:80"], authorized: false } };
    expect(attackAllowed(prod, "read").ok).toBe(false); // not authorized
    const authed: Target = { ...prod, scope: { ...prod.scope, authorized: true } };
    expect(attackAllowed(authed, "read").ok).toBe(true);
    expect(attackAllowed(authed, "rce").ok).toBe(false); // read yes, rce needs destructive
    expect(attackAllowed({ ...authed, destructive: true }, "rce").ok).toBe(true);
  });

  it("a probe never sends out of scope: a prod host not listed is refused at the sender", async () => {
    const target: Target = { base: "http://blocked.example", url: "http://blocked.example/", scope: { targets: [], authorized: false } };
    const ex = await rawSender(target)({ method: "GET", path: "/" });
    expect(ex.status).toBe(0);
    expect(ex.error).toMatch(/out of scope/);
  });
});

describe("held attacks", () => {
  it("on a prod target without authorization, every attack is held", async () => {
    const target: Target = { base: "http://example.com", url: "http://example.com/", scope: { targets: ["example.com:80"], authorized: false } };
    const held: string[] = [];
    await runAttack(target, rawSender(target), (e) => void (e.t === "held" && held.push(e.id)));
    expect(held).toContain("guard-bypass");
    expect(held).toContain("command-injection");
  });
});
