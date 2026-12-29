import { expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { mask } from "./mask.js";

test("masks keys, addresses, documents and home folders", () => {
  const out = mask('nvapi-abcdefghijklmnopqrstuvwx 10.1.2.3 ORACLE_PASSWORD="hunter22" 12345678901 /home/maria/app');
  for (const leak of ["abcdefghij", "10.1.2", "hunter22", "12345678901", "maria"]) expect(out).not.toContain(leak);
  expect(out).toContain("/home/‹USER›/app");
});

test("masks the values of the project's .env", () => {
  const project = mkdtempSync(join(tmpdir(), "phx-mask-"));
  try {
    writeFileSync(join(project, ".env"), "DB_HOST=banco-interno-7\n");
    expect(mask("caiu em banco-interno-7 agora", project)).not.toContain("banco-interno-7");
  } finally {
    rmSync(project, { recursive: true, force: true });
  }
});
