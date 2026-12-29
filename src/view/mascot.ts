import type { Seg } from "../text/segments.js";
import { LUME_SIZES, type LumeSize } from "./lumePixels.js";

/**
 * Lume, the mascot on the welcome screen: a deep-sea anglerfish (graphite and purple, red eye,
 * needle teeth). The terracotta lure is Claude, which lights the way and decides.
 *
 * The picture is assets/lume.png, baked at a few widths by scripts/lume-pixels.py, and drawn with
 * half blocks (▀ ▄): one cell holds two pixels, the top in fg and the bottom in bg. `tick` is the
 * UI frame counter (one step every 120 ms); the loop is 40 ticks: the lure pulses and the eye
 * blinks now and then. Frames are cached.
 */

type RGB = [number, number, number];
type Pixels = (RGB | null)[][];

/** Columns on a wide welcome screen; MEDIUM and SMALL for narrower windows. */
export const MASCOT_WIDTH = 44;
export const MASCOT_MEDIUM_WIDTH = 36;
export const MASCOT_SMALL_WIDTH = 24;

/** Skin colour that covers the eye while it blinks. */
const LID: RGB = [43, 36, 51];

const decoded = new Map<number, Pixels>();
function pixels(s: LumeSize): Pixels {
  let img = decoded.get(s.w);
  if (img) return img;
  const raw = Buffer.from(s.rgba, "base64");
  img = [];
  for (let y = 0; y < s.h; y++) {
    const row: (RGB | null)[] = [];
    for (let x = 0; x < s.w; x++) {
      const i = (y * s.w + x) * 4;
      row.push(raw[i + 3] ? [raw[i]!, raw[i + 1]!, raw[i + 2]!] : null);
    }
    img.push(row);
  }
  decoded.set(s.w, img);
  return img;
}

/** Where the tail fin meets the body, as a share of the width from the left. */
const TAIL_BASE = 0.2;

/**
 * The picture with the lure at `glow` (0.6–1.0), the eye shut when `blink`, and the tail fin
 * swung by `swing` (0 = seen full, ±1 = turned the most to one side or the other). Seen from the side, a tail beating
 * from one side to the other looks narrower as it turns, so the fin is squeezed towards its base;
 * the rest of the fish stays still.
 */
function render(s: LumeSize, glow: number, blink: boolean, swing: number): Pixels {
  // `swing` < 0 turns the fin towards the viewer (a touch lighter), > 0 away (darker).
  const turn = Math.abs(swing);
  const lureR = s.w * 0.11;
  const src = pixels(s);
  const base = s.w * TAIL_BASE;
  const scale = 1 - 0.3 * turn;
  const shade = 1 - 0.12 * swing;
  return src.map((row, y) =>
    row.map((_, x) => {
      // In the fin, read further out from the base (the fin looks shorter), blending the two
      // nearest source pixels so the fin slides smoothly instead of jumping a pixel at a time.
      const c0 = x < base ? sample(row, base - (base - x - 0.5) / scale - 0.5) : row[x]!;
      if (!c0) return null;
      const c = x < base ? (c0.map((v) => Math.min(255, v * shade)) as RGB) : c0;
      // The red iris and its white glint go under the lid.
      if (blink && Math.hypot(x + 0.5 - s.eye[0], y + 0.5 - s.eye[1]) < s.eyeR && c[0] > 90 && (c[0] > c[1] * 1.6 || Math.min(...c) > 170)) return LID;
      const d = Math.hypot(x + 0.5 - s.lure[0], y + 0.5 - s.lure[1]);
      if (d >= lureR) return c;
      // Brighter or dimmer than the source as the light breathes; strongest at its centre.
      const k = 1 + (glow - 0.8) * 1.4 * (1 - d / lureR);
      return c.map((v) => Math.max(0, Math.min(255, v * k))) as RGB;
    }),
  );
}

/** The colour at fractional column `fx`, mixing its two neighbours; null where both are background. */
function sample(row: (RGB | null)[], fx: number): RGB | null {
  if (fx < -0.5) return null;
  const x0 = Math.floor(fx);
  const t = fx - x0;
  const a = row[x0] ?? null;
  const b = row[x0 + 1] ?? null;
  if (!a && !b) return null;
  // At the fin's edge, keep the pixel only while it is mostly fin.
  if (!a) return t > 0.5 ? b : null;
  if (!b) return t < 0.5 ? a : null;
  return a.map((v, i) => v + (b[i]! - v) * t) as RGB;
}

const toHex = (c: RGB) => "#" + c.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");

function toRows(img: Pixels): Seg[][] {
  const rows: Seg[][] = [];
  for (let y = 0; y < img.length; y += 2) {
    const segs: Seg[] = [];
    for (let x = 0; x < img[0]!.length; x++) {
      const a = img[y]![x];
      const b = img[y + 1]?.[x];
      const seg: Seg = a ? { text: "▀", fg: toHex(a), bg: b ? toHex(b) : undefined } : b ? { text: "▄", fg: toHex(b) } : { text: " " };
      if (seg.bg === undefined) delete seg.bg;
      const last = segs[segs.length - 1];
      if (last && last.fg === seg.fg && last.bg === seg.bg) last.text += seg.text;
      else segs.push(seg);
    }
    rows.push(segs);
  }
  return rows;
}

const cache = new Map<string, Seg[][]>();

/** The widest baked size that fits in `maxWidth` columns (the smallest when none does). */
function sizeFor(maxWidth: number): LumeSize {
  const sizes = [...LUME_SIZES].sort((a, b) => b.w - a.w);
  return sizes.find((s) => s.w <= maxWidth) ?? sizes[sizes.length - 1]!;
}

/**
 * One row of segments per two pixel rows, at the widest size that fits in `maxWidth` (44 columns
 * on any normal window). Loop of 40 ticks: the tail fin beats slowly from side to side twice, the
 * lure breathes, and the eye blinks now and then.
 */
export function lumeRows(tick: number, maxWidth = Infinity): Seg[][] {
  const k = ((tick % 40) + 40) % 40;
  const blink = k === 12 || k === 13 || k === 31;
  // the lure breathes: 5 glow levels along the loop
  const level = Math.round((0.5 + 0.5 * Math.cos((k / 40) * 2 * Math.PI)) * 4);
  // one slow beat every 20 ticks (2.4 s): the fin turns to one side, back, to the other side, back
  const swing = Math.sin((k / 20) * 2 * Math.PI);
  const size = sizeFor(maxWidth);
  const id = `${k}:${size.w}`;
  let rows = cache.get(id);
  if (!rows) {
    rows = toRows(render(size, 0.6 + level * 0.1, blink, swing));
    cache.set(id, rows);
  }
  return rows;
}
