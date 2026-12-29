/**
 * A drawing surface in terminal cells. Shapes are drawn with braille characters (2×4 dots per cell,
 * and a dot is about square), text and markers on top. A cell has one colour: the highest `rank`
 * drawn in it wins, so a data line is never painted over by a grid line.
 */
import { type Row, type Seg, graphemes, width } from "./segments.js";

interface Cell {
  bits: number;
  fg?: string;
  rank: number;
  char?: string;
  bold?: boolean;
  bg?: string;
  action?: string;
}

/** Bit of each dot, by [column][row] inside the cell. */
const DOT = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

export class Canvas {
  private readonly cells: Cell[];
  constructor(readonly cols: number, readonly rows: number) {
    this.cells = Array.from({ length: Math.max(0, cols * rows) }, () => ({ bits: 0, rank: -1 }));
  }
  /** Size in dots. */
  get w(): number {
    return this.cols * 2;
  }
  get h(): number {
    return this.rows * 4;
  }
  private cell(col: number, row: number): Cell | undefined {
    return col >= 0 && row >= 0 && col < this.cols && row < this.rows ? this.cells[row * this.cols + col] : undefined;
  }

  dot(x: number, y: number, fg: string, rank: number, action?: string): void {
    const px = Math.round(x);
    const py = Math.round(y);
    const c = this.cell(px >> 1, py >> 2);
    if (!c) return;
    c.bits |= DOT[px & 1]![py & 3]!;
    if (rank >= c.rank) {
      c.rank = rank;
      c.fg = fg;
      c.action = action ?? c.action;
    }
  }

  /** A line; `every` > 1 leaves gaps, for grids and faint links. */
  line(x1: number, y1: number, x2: number, y2: number, fg: string, rank: number, every = 1): void {
    const n = Math.max(1, Math.ceil(Math.max(Math.abs(x2 - x1), Math.abs(y2 - y1))));
    for (let i = 0; i <= n; i += every) this.dot(x1 + ((x2 - x1) * i) / n, y1 + ((y2 - y1) * i) / n, fg, rank);
  }

  background(col: number, row: number, bg: string): void {
    const c = this.cell(col, row);
    if (c) c.bg = bg;
  }

  /** Text over the drawing, from cell (col, row); what falls outside is cut. */
  text(col: number, row: number, str: string, o: { fg: string; bg?: string; bold?: boolean; action?: string }): void {
    let at = Math.round(col);
    for (const g of graphemes(str)) {
      const c = this.cell(at, row);
      at += width(g);
      if (!c || width(g) !== 1) continue;
      Object.assign(c, { char: g, fg: o.fg, bold: o.bold, rank: Infinity, bg: o.bg ?? c.bg, action: o.action ?? c.action });
    }
  }

  toRows(): Row[] {
    return Array.from({ length: this.rows }, (_, r) => {
      const segs: Seg[] = [];
      for (const c of this.cells.slice(r * this.cols, (r + 1) * this.cols)) {
        const text = c.char ?? (c.bits ? String.fromCharCode(0x2800 + c.bits) : " ");
        const seg: Seg = { text, fg: text === " " ? undefined : c.fg, bg: c.bg, bold: c.bold, action: c.action };
        const last = segs.at(-1);
        if (last && last.fg === seg.fg && last.bg === seg.bg && last.bold === seg.bold && last.action === seg.action) last.text += text;
        else segs.push(seg);
      }
      return { segs };
    });
  }
}
