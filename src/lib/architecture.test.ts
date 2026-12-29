import { expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { architecturePrompt } from "./architecture.js";
import { GENERATED } from "../../web/src/lib/architecture";

test("a session only hears about the architecture where there is one", () => {
  const dir = mkdtempSync(join(tmpdir(), "phx-arch-"));
  try {
    expect(architecturePrompt(dir)).toBe("");
    mkdirSync(join(dir, "docs"));
    writeFileSync(join(dir, "docs", GENERATED), "# Shop\n");
    expect(architecturePrompt(dir)).toContain(`docs/${GENERATED}`);
  } finally {
    rmSync(dir, { recursive: true });
  }
});
