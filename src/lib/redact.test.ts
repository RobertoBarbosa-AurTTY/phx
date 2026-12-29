import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { addSecret, openTermsFile, redact } from "./redact.js";

const clean = (text: string) => redact(text, "/nonexistent").text;
/** Made up. Built in pieces so that secret scanners do not flag this file. */
const L = "Zx9Kq2Lm8Rt4Vb7Np3Wd";

test("masks e-mail, CPF and token", () => {
  const { text, count } = redact("pedido de joao@x.com.br cpf 123.456.789-09 Authorization: Bearer abcdefghijklmnop", "/nonexistent");
  for (const leak of ["joao@x.com.br", "123.456.789-09", "abcdefghijklmnop"]) expect(text).not.toContain(leak);
  expect(text).toContain("‹CPF›");
  expect(count).toBe(3);
});

describe("never lets out", () => {
  const cases: [string, string, string?][] = [
    ["an env line", `DB_PASSWORD=${L}`],
    ["an env key", `export OPENAI_API_KEY=${L}`],
    ["a quoted env value", `SECRET_KEY="${L}"`],
    ["a password that starts with $", `PASSWORD=$${L}`],
    ["a lowercase one that starts with $", "password=$ecret9xyz", "ecret9xyz"],
    ["a camelCase name", `{"dbPassword":"${L}"}`],
    ["a quoted value with spaces", `senha: "abc def ${L}"`],
    ["a quoted value with a comma", `password="ab,${L}"`],
    ["a password in a sentence", `a senha é ${L}`],
    ["a URL without user", `redis://:${L}@host:6379`],
    ["a URL password with @", `postgres://u:p@${L}@host/db`],
    ["a GitHub key", `github_pat_${L}${L}`],
    ["an NVIDIA key", `nvapi-${L}${L}`],
    ["a Stripe key", `sk_live_${L}`],
    ["an npm key", `npm_${L}${L}`],
    ["an Anthropic key", `sk-ant-${L}`],
    ["a lowercase bearer", `authorization: bearer ${L}`],
    ["every cookie of the header", `Cookie: a=1; sid=${L}`],
    ["a private key", `-----BEGIN PRIVATE KEY-----\n${L}\n-----END PRIVATE KEY-----`],
    ["a private key cut short", `-----BEGIN PRIVATE KEY-----\n${L}\n`],
    ["a CPF without dots", "cliente 12345678909 ok", "12345678909"],
    ["a mistyped CPF with its label", "cpf 12345678900", "12345678900"],
    ["a CNPJ", "11.222.333/0001-81", "222.333"],
    ["a CNPJ with letters", "12.ABC.345/01DE-35", "ABC.345"],
    ["a CNPJ without dots", "empresa 11222333000181", "11222333000181"],
    ["a mobile", "ligue 82 98765-4321", "98765-4321"],
    ["a mobile with the 9 apart", "(82) 9 8765-4321", "8765-4321"],
    ["a mobile with +55", "+5582987654321", "987654321"],
    ["a landline", "(82) 3333-4444", "3333-4444"],
  ];
  for (const [name, text, leak = L] of cases)
    test(name, () => {
      const r = redact(text, "/nonexistent");
      expect(r.text).not.toContain(leak);
      expect(r.count).toBeGreaterThan(0);
    });
});

test("leaves ordinary text and code alone", () => {
  for (const text of [
    "max_tokens=4096",
    "tokenCount: 12",
    "a senha é inválida",
    "const apiKey = process.env.OPENAI_API_KEY;",
    "API_KEY=\nPORT=3000",
    "id 12345678901",
    "11111111111",
    "1735300000000",
    "2026-12-27 13:10",
    "http://localhost:3000/api?x=1",
    "basic understanding of the token economy",
  ])
    expect(redact(text, "/nonexistent")).toEqual({ text, count: 0 });
});

test("keeps what is around the secret readable", () => {
  expect(clean(`postgres://app:${L}@db.host/loja`)).toBe("postgres://app:‹PASSWORD›@db.host/loja");
  expect(clean(`DB_PASSWORD=${L}\nPORT=3000`)).toBe("DB_PASSWORD=‹SECRET›\nPORT=3000");
  expect(clean(`-----BEGIN PRIVATE KEY-----\n${L}\n\nwhat is this?`)).toBe("‹PRIVATE_KEY›\n\nwhat is this?");
});

test("masking twice changes nothing more", () => {
  const once = clean(`DB_PASSWORD=${L} token: "${L}" cpf 123.456.789-09 (82) 98765-4321 a@b.com`);
  expect(redact(once, "/nonexistent")).toEqual({ text: once, count: 0 });
});

test("a long paste does not freeze the chat", () => {
  const start = performance.now();
  for (const text of ["a".repeat(200_000), "a-".repeat(100_000), "password ".repeat(20_000), "x: 'a\\".repeat(30_000)]) clean(text);
  expect(performance.now() - start).toBeLessThan(2000);
});

test("a /secret value is masked whole, even when it contains another one", () => {
  addSecret("SHORT", "quartz");
  addSecret("LONG", "quartz-and-more");
  expect(clean("use quartz-and-more, not quartz")).toBe("use ‹SECRET:LONG›, not ‹SECRET:SHORT›");
});

describe(".env values", () => {
  let dir: string;
  beforeAll(() => {
    dir = mkdtempSync(join(tmpdir(), "phx-redact-"));
    writeFileSync(join(dir, ".env"), 'export HOST_NAME="wise-otter"\nPORT=300000\nMODE=production\nTINY=abc\n');
    writeFileSync(join(dir, ".env.example"), "SAMPLE=placeholder\n");
  });
  afterAll(() => rmSync(dir, { recursive: true, force: true }));

  test("are masked by name wherever they show up", () => {
    expect(redact("connect to wise-otter now", dir)).toEqual({ text: "connect to ‹ENV:HOST_NAME› now", count: 1 });
  });
  test("obvious ones and the example file stay", () => {
    const text = "300000 production abc placeholder";
    expect(redact(text, dir)).toEqual({ text, count: 0 });
  });
  test("a changed file is read again", () => {
    writeFileSync(join(dir, ".env.local"), "NEW_ONE=silver-fern\n");
    expect(redact("silver-fern", dir).text).toBe("‹ENV:NEW_ONE›");
  });
});

describe("the user's own terms", () => {
  const saved = process.env.XDG_CONFIG_HOME;
  const dir = mkdtempSync(join(tmpdir(), "phx-terms-"));
  const terms = (text: string) => writeFileSync(join(dir, "phoenix-a/mask.txt"), text);
  beforeAll(() => {
    process.env.XDG_CONFIG_HOME = dir;
    openTermsFile();
  });
  afterAll(() => {
    saved === undefined ? delete process.env.XDG_CONFIG_HOME : (process.env.XDG_CONFIG_HOME = saved);
    rmSync(dir, { recursive: true, force: true });
  });

  test("the file starts with an explanation that hides nothing, only for the user", () => {
    expect(clean("acme and api.acme.com.br")).toBe("acme and api.acme.com.br");
    expect(statSync(join(dir, "phoenix-a/mask.txt")).mode & 0o777).toBe(0o600);
  });
  test("the whole word goes, in any case, and it is counted", () => {
    terms("# mine\nacme\njoão da silva\nsrv-\\d+\n");
    expect(redact("ACME: api.acme.com.br caiu no srv-12, avisa João da Silva", "/nonexistent")).toEqual({ text: "‹INTERNAL›: ‹INTERNAL› caiu no ‹INTERNAL›, avisa ‹INTERNAL›", count: 4 });
  });
  test("a line that is no regular expression, or matches anything, is taken as written", () => {
    terms("acme (sp\n.*\nglobex\n");
    expect(clean("pedido da acme (sp e da Globex hoje")).toBe("pedido da ‹INTERNAL› e da ‹INTERNAL› hoje");
  });
  test("a path of a file that exists stays for the tab's model only", () => {
    const project = join(dir, "acme-api");
    mkdirSync(join(project, "src/acme"), { recursive: true });
    writeFileSync(join(project, "src/acme/a.ts"), "");
    terms("acme");
    const text = `veja @src/acme/a.ts:3, ${project}/src e acme/nope.ts da acme`;
    expect(redact(text, project, true).text).toBe(`veja @src/acme/a.ts:3, ${project}/src e ‹INTERNAL›/nope.ts da ‹INTERNAL›`);
    expect(redact(text, project).text).not.toContain("acme");
  });
  test("one endless word does not freeze it", () => {
    terms("acme");
    const start = performance.now();
    clean("a".repeat(300_000));
    expect(performance.now() - start).toBeLessThan(2000);
  });
});

test("private addresses go; public ones, versions and this computer stay", () => {
  expect(clean("10.1.2.3 172.16.0.9:5432 http://192.168.0.10/x")).toBe("‹IP› ‹IP›:5432 http://‹IP›/x");
  const stay = "127.0.0.1:3000 0.0.0.0 8.8.8.8 172.40.1.1 1.10.2.3.4 v10.2.3";
  expect(clean(stay)).toBe(stay);
});
