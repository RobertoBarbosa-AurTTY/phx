import { expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** Talks to a real server process of phx, with its files in a temp folder. */
async function talk(server: string, requests: object[]): Promise<any[]> {
  const home = mkdtempSync(join(tmpdir(), "phx-mcp-"));
  const p = Bun.spawn([process.execPath, "--no-env-file", join(import.meta.dir, server)], {
    env: { PATH: process.env.PATH, HOME: home, CTUI_TICKETS: join(home, "tickets"), CTUI_PROJECT: "demo" }, stdin: "pipe", stdout: "pipe", stderr: "ignore", timeout: 10_000,
  });
  const out: any[] = [];
  let buf = "";
  const reader = p.stdout.getReader();
  // One at a time: the next request may depend on what this one wrote.
  for (const [i, r] of requests.entries()) {
    p.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: i, ...r })}\n`);
    p.stdin.flush();
    while (!buf.includes("\n")) buf += new TextDecoder().decode((await reader.read()).value);
    out.push(JSON.parse(buf.slice(0, buf.indexOf("\n"))));
    buf = buf.slice(buf.indexOf("\n") + 1);
  }
  p.kill();
  await p.exited;
  rmSync(home, { recursive: true, force: true });
  return out;
}
const use = (name: string, args: object) => ({ method: "tools/call", params: { name, arguments: args } });

test("tickets: opens, lists and closes, and says what is wrong as an error", async () => {
  const [init, list, opened, open, bad, unknown] = await talk("tickets.ts", [
    { method: "initialize", params: { protocolVersion: "2025-06-18" } },
    { method: "tools/list" },
    use("ticket_open", { title: "Fix it", scope: "all of it" }),
    use("ticket_list", {}),
    use("ticket_status", { id: 99, status: "done" }),
    { method: "nope" },
  ]);
  expect(init.result).toMatchObject({ protocolVersion: "2025-06-18", serverInfo: { name: "tickets" } });
  expect(list.result.tools.map((t: { name: string }) => t.name)).toEqual(["ticket_open", "ticket_status", "ticket_list"]);
  expect(opened.result.content[0].text).toBe("ticket #1 opened: Fix it");
  expect(open.result.content[0].text).toBe("#1 [open] Fix it — all of it");
  expect(bad.result).toMatchObject({ isError: true, content: [{ text: "ticket #99 does not exist" }] });
  expect(unknown.error.code).toBe(-32601);
}, 15_000);

test("radar: offers its tool, and an empty topic never reaches Grok", async () => {
  const [list, empty] = await talk("radar.ts", [{ method: "tools/list" }, use("radar_search", { topic: " " })]);
  expect(list.result.tools).toHaveLength(1);
  expect(empty.result).toMatchObject({ isError: true, content: [{ text: "topic is required" }] });
}, 15_000);
