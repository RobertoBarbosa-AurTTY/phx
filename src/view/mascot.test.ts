import { describe, expect, test } from "bun:test";
import { width } from "../text/segments.js";
import { MASCOT_MEDIUM_WIDTH, MASCOT_SMALL_WIDTH, MASCOT_WIDTH, lumeRows } from "./mascot.js";

const rowWidth = (r: { text: string }[]) => r.reduce((n, s) => n + width(s.text), 0);

describe("Lume on the welcome screen", () => {
  test("the widest size that fits: 44, 36 or 24 columns, every row exactly that wide", () => {
    for (const [max, w] of [[Infinity, MASCOT_WIDTH], [40, MASCOT_MEDIUM_WIDTH], [30, MASCOT_SMALL_WIDTH], [10, MASCOT_SMALL_WIDTH]] as const) {
      const rows = lumeRows(0, max);
      expect(rows.length).toBeGreaterThan(8);
      for (const r of rows) expect(rowWidth(r)).toBe(w);
    }
  });

  test("the eye blinks and the light pulses", () => {
    const colors = (tick: number) => JSON.stringify(lumeRows(tick));
    expect(colors(12)).not.toBe(colors(11)); // blink
    expect(colors(20)).not.toBe(colors(0)); // the lure dims halfway through the loop
    expect(colors(40)).toBe(colors(0)); // the loop repeats
  });

  test("it swims: only the tail fin moves", () => {
    const strip = (tick: number, from: number, to: number) =>
      JSON.stringify(lumeRows(tick).map((r) => r.flatMap((seg) => [...seg.text].map(() => seg.fg + "/" + seg.bg)).slice(from, to)));
    expect(strip(0, 0, 8)).not.toBe(strip(2, 0, 8)); // the fin turns
    expect(strip(0, 12, 30)).toBe(strip(2, 12, 30)); // the body stays still
  });
});
