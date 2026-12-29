import { afterAll, beforeAll, describe, expect, it } from "bun:test";
import { type Scope, hostPort, inScope, reflects, send } from "./repeater.js";

const open: Scope = { targets: [], authorized: false };

describe("inScope", () => {
  it("always allows loopback, whatever the scope", () => {
    expect(inScope("http://localhost:3000/p", open).ok).toBe(true);
    expect(inScope("http://127.0.0.1:8080/", open).ok).toBe(true);
  });
  it("refuses a non-loopback host that is not listed", () => {
    const r = inScope("http://work.example.com/app", open);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.reason).toMatch(/not in scope/);
  });
  it("refuses a listed host while the scope is not authorized", () => {
    const r = inScope("http://work.example.com/app", { targets: ["work.example.com"], authorized: false });
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.reason).toMatch(/written authorization/);
  });
  it("allows a listed host once the scope is authorized", () => {
    expect(inScope("http://work.example.com/app", { targets: ["work.example.com"], authorized: true }).ok).toBe(true);
  });
  it("matches host:port exactly when the target carries a port", () => {
    const scope: Scope = { targets: ["work.example.com:8443"], authorized: true };
    expect(inScope("http://work.example.com:8443/", scope).ok).toBe(true);
    expect(inScope("http://work.example.com:9999/", scope).ok).toBe(false);
  });
  it("refuses a scheme that is not http(s)", () => {
    expect(inScope("file:///etc/passwd", { targets: [], authorized: true }).ok).toBe(false);
    expect(inScope("ftp://127.0.0.1/", open).ok).toBe(false);
  });
  it("fills the default port into host:port", () => {
    expect(hostPort(new URL("http://a.com/x"))).toBe("a.com:80");
    expect(hostPort(new URL("https://a.com/x"))).toBe("a.com:443");
  });
});

describe("reflects", () => {
  it("sees a raw reflection and tells it from an escaped one", () => {
    const payload = "<script>alert(1)</script>";
    expect(reflects(payload, `<h1>${payload}</h1>`)).toEqual({ rawReflected: true, escapedReflected: false });
    expect(reflects(payload, "<h1>&lt;script&gt;alert(1)&lt;/script&gt;</h1>")).toEqual({ rawReflected: false, escapedReflected: true });
    expect(reflects(payload, "<h1>hello</h1>")).toEqual({ rawReflected: false, escapedReflected: false });
  });
});

describe("send (against a local test server)", () => {
  let server: ReturnType<typeof Bun.serve>;
  let base: string;
  beforeAll(() => {
    // The test owns this server; it is loopback, so nothing external is ever touched.
    server = Bun.serve({
      port: 0,
      fetch(req) {
        const u = new URL(req.url);
        if (u.pathname === "/p") return new Response(`<h1>${u.searchParams.get("name") ?? ""}</h1>`, { headers: { "content-type": "text/html" } });
        if (u.pathname === "/redir") return new Response(null, { status: 302, headers: { location: "/p" } });
        return new Response("ok");
      },
    });
    base = `http://127.0.0.1:${server.port}`;
  });
  afterAll(() => server.stop(true));

  it("sends and returns the raw body, with timing and size", async () => {
    const res = await send({ method: "GET", url: `${base}/p?name=<script>alert(1)</script>`, headers: {} }, open);
    expect(res.status).toBe(200);
    expect(res.body).toContain("<script>alert(1)</script>");
    expect(res.bytes).toBeGreaterThan(0);
    expect(reflects("<script>alert(1)</script>", res.body).rawReflected).toBe(true);
  });

  it("does not follow redirects: you see the exact response", async () => {
    const res = await send({ method: "GET", url: `${base}/redir`, headers: {} }, open);
    expect(res.status).toBe(302);
    expect(res.headers.location).toBe("/p");
  });

  it("refuses an out-of-scope host and sends nothing", async () => {
    let sent = false;
    const spy = async (...a: [string, RequestInit?]) => {
      sent = true;
      return fetch(...a);
    };
    await expect(send({ method: "GET", url: "http://work.example.com/", headers: {} }, open, { fetchImpl: spy })).rejects.toThrow(/Out of scope/);
    expect(sent).toBe(false);
  });
});
