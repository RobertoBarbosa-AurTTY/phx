import { expect, test } from "vitest";
import type { Exchange } from "@/lib/attack";
import { asCurl, diffLines, methodPath, neighbours, pathNumber, testScript, verdictOf } from "./bench";

test("a raw request becomes the same call as curl, without the Host line", () => {
  const curl = asCurl("http://127.0.0.1:3000/", "GET /api/orders/1 HTTP/1.1\nHost: 127.0.0.1:3000\nAccept: application/json");
  expect(curl).toBe("curl -sS -H 'Accept: application/json' 'http://127.0.0.1:3000/api/orders/1'");
});

test("a POST keeps the method and the body, and single quotes are escaped", () => {
  const curl = asCurl("http://h:3000", "POST /api/reviews HTTP/1.1\nContent-Type: application/json\n\n{\"text\":\"it's fine\"}");
  expect(curl).toContain("-X POST");
  expect(curl).toContain("-H 'Content-Type: application/json'");
  expect(curl).toContain("--data '{\"text\":\"it'\\''s fine\"}'");
  expect(curl).toContain("'http://h:3000/api/reviews'");
});

test("the path number is the last id, and make() swaps only it", () => {
  const pn = pathNumber("GET /api/orders/1042 HTTP/1.1\nHost: 127.0.0.1:3000");
  expect(pn?.n).toBe(1042);
  expect(pn?.make(1043)).toBe("GET /api/orders/1043 HTTP/1.1\nHost: 127.0.0.1:3000");
  expect(pathNumber("GET /api/orders HTTP/1.1")).toBeUndefined();
});

test("neighbours walk around the id and never go below zero", () => {
  expect(neighbours(1042)).toEqual([1041, 1042, 1043, 1044]);
  expect(neighbours(0)).toEqual([0, 1, 2]);
});

test("the diff marks only the lines that are not in a normal access", () => {
  const diff = diffLines('{"ok":true}\n"shared"', '{"ok":true}\n"leaked"');
  expect(diff.map((l) => l.added)).toEqual([false, true]);
});

const ex = (status: number, body = ""): Exchange => ({ method: "GET", path: "/", reqHeaders: {}, status, resHeaders: {}, resBody: body, ms: 1 });

test("the verdict calls it out when the account passes where a normal access is blocked", () => {
  expect(verdictOf("ana", ex(200, "x"), "nobody", ex(401))).toMatch(/^GOT IN/);
  expect(verdictOf("ana", ex(200, "x"), "nobody", ex(200, "x"))).toBeUndefined();
  expect(verdictOf("ana", ex(200, "bruno"), "bruno", ex(200, "ana"))).toMatch(/data differs/);
  expect(verdictOf("ana", ex(404), "nobody", ex(401))).toBeUndefined();
});

test("the generated test fails on a 2xx and never carries a real token", () => {
  const sh = testScript("http://127.0.0.1:3000", "GET /api/orders/1042 HTTP/1.1\nHost: h", "ana", "Authorization: Bearer secret-xyz");
  expect(sh).toContain("-H 'Authorization: Bearer <ana session>'");
  expect(sh).not.toContain("secret-xyz");
  expect(sh).toContain('if [ "$code" -ge 200 ] && [ "$code" -lt 300 ]; then');
  expect(methodPath("GET /api/orders/1042 HTTP/1.1").path).toBe("/api/orders/1042");
});
