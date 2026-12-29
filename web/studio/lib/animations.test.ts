import { existsSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { ANIMATIONS, animationOf, animationPart } from "./animations";

describe("animations", () => {
  it("has a file for every entry and recognizes the part it makes", () => {
    for (const a of ANIMATIONS) {
      expect(existsSync(join(__dirname, "..", "public", "animations", a.file))).toBe(true);
      expect(animationOf(animationPart(a).src)).toBe(a);
    }
    expect(animationOf("https://example.com/splash-fire.webp")).toBeUndefined();
  });
});
