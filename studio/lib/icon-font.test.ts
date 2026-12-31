import { existsSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const read = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

/** The phx window blocks outside fonts: without a local one, every icon shows its name cut short. */
describe("icon font", () => {
  it("is served by the app", () => {
    const file = read("../app/globals.css").match(/url\("(@fontsource-variable\/material-symbols-rounded\/[^"]+)"\)/)?.[1];
    expect(file).toBeDefined();
    expect(existsSync(new URL(`../node_modules/${file}`, import.meta.url))).toBe(true);
  });

  it("is not asked of Google", () => {
    expect(read("../app/layout.tsx")).not.toContain("family=Material+Symbols");
  });
});
