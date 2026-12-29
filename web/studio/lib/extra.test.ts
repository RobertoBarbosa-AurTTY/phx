import { afterEach, describe, expect, it } from "vitest";

import { EXTRA_KINDS } from "./extra";
import { type Lang, setGlobalLang } from "./i18n";
import { buildPrompt } from "./prompt";
import { DEFAULT_THEME, type Doc, KIND_SPEC, makeItem, paletteOf, sizeOf, type Variant, variantStyle } from "./tokens";

const LANGS: Lang[] = ["ja", "en", "zh", "ko"];
const NEW_STYLES: Variant[] = ["gradient", "glass", "neon", "hard"];

const doc = (items: ReturnType<typeof makeItem>[]): Doc => ({
  frames: [{ id: "f", name: "Home", x: 0, y: 0 }],
  groups: items.map((it, i) => ({ id: `g${i}`, frame: "f", x: 16, y: 16 + i * 80, axis: "x" as const, items: [it] })),
  paletteKey: "purple",
  frame: "phone",
  title: "t",
  brief: "",
  theme: DEFAULT_THEME,
});

afterEach(() => setGlobalLang("en"));

describe("the parts added in phx", () => {
  it.each(LANGS)("reach the prompt with their content (%s)", (lang) => {
    setGlobalLang(lang);
    const items = EXTRA_KINDS.map((k) => makeItem(k));
    const prompt = buildPrompt(doc(items), {}, undefined, lang);
    expect(prompt).not.toContain("undefined");
    expect(prompt).toContain("data table");
    expect(prompt).toContain("AB-100;A-01-03;42");
    for (const k of EXTRA_KINDS) expect(sizeOf(makeItem(k), {}).h).toBeGreaterThan(0);
  });

  it.each(LANGS)("describes the new styles (%s)", (lang) => {
    setGlobalLang(lang);
    const items = NEW_STYLES.map((variant) => ({ ...makeItem("button"), variant }));
    const prompt = buildPrompt(doc(items), {}, undefined, lang);
    expect(prompt).not.toContain("undefined");
    expect(prompt).toContain("#e0607e");
  });

  it("paints every new style and keeps a table as tall as its rows", () => {
    for (const v of NEW_STYLES) expect(variantStyle(v, paletteOf("purple")).background).toBeTruthy();
    expect(sizeOf({ ...makeItem("table"), supporting: "a|b|c|d|e" }, {}).h).toBeGreaterThan(KIND_SPEC.table.h);
  });
});
