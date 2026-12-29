import { afterAll, beforeAll, describe, expect, it } from "bun:test";
import { type Server, createServer } from "node:http";
import { rawSender } from "./attack.js";
import { crawl } from "./crawl.js";

/** A small site: a home with links and a search form, a product page that takes ?id=, and an off-site link. */
function site(): Server {
  return createServer((req, res) => {
    const u = new URL(req.url ?? "/", "http://x");
    const html = (b: string) => res.writeHead(200, { "content-type": "text/html" }).end(`<!doctype html><html><body>${b}</body></html>`);
    if (u.pathname === "/") {
      html(`
        <a href="/about">About</a>
        <a href="/product?id=5">A product</a>
        <a href="https://other.example/x">off-site, must be ignored</a>
        <a href="mailto:a@b.c">mail, ignored</a>
        <form action="/search" method="get"><input name="q" value=""><input name="page" value="1"></form>
        <form action="/login" method="post"><input name="user"><input name="pass" type="password"></form>
        <form action="/avatar" method="post" enctype="multipart/form-data"><input type="file" name="pic"></form>
      `);
    } else if (u.pathname === "/about") {
      html(`<a href="/">home</a><a href="/deep?ref=1">deep</a>`);
    } else if (u.pathname === "/product") {
      html(`you asked for ${u.searchParams.get("id")}`);
    } else {
      html("ok");
    }
  });
}

let server: Server;
let origin = "";
beforeAll(async () => {
  server = site();
  await new Promise<void>((r) => server.listen(0, "127.0.0.1", r));
  origin = `http://127.0.0.1:${(server.address() as { port: number }).port}`;
});
afterAll(() => server.close());

const sender = () => rawSender({ base: origin, url: origin, scope: { targets: [], authorized: false } });

describe("the crawler maps the attack surface", () => {
  it("finds links with a query, GET and POST forms, and stays same-origin", async () => {
    const s = await crawl(`${origin}/`, sender());
    const paths = s.endpoints.map((e) => `${e.method} ${e.path}`);

    expect(paths).toContain("GET /product"); // a link that carries ?id=
    expect(paths).toContain("GET /search"); // the GET form
    expect(paths).toContain("POST /login"); // the POST form
    expect(paths).toContain("GET /deep"); // reached by following /about

    const search = s.endpoints.find((e) => e.path === "/search")!;
    expect(Object.keys(search.query).sort()).toEqual(["page", "q"]);
    const login = s.endpoints.find((e) => e.path === "/login")!;
    expect(login.method).toBe("POST");
    expect(Object.keys(login.body ?? {}).sort()).toEqual(["pass", "user"]);

    const avatar = s.endpoints.find((e) => e.path === "/avatar")!; // a file-upload form
    expect(avatar.files).toEqual(["pic"]);

    // nothing off-site is ever listed as an endpoint
    expect(s.endpoints.some((e) => e.path.includes("other.example"))).toBe(false);
    expect(s.pages).toBeGreaterThan(1);
  });

  it("obeys the page budget and says so", async () => {
    const s = await crawl(`${origin}/`, sender(), { maxPages: 1 });
    expect(s.pages).toBe(1);
    expect(s.notes.join(" ")).toMatch(/budget/);
  });
});
