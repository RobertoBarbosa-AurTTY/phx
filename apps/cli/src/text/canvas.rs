//! A drawing in cells: shapes in braille (2×4 dots a cell, and a dot is about square), text and marks over them. A cell has
//! one colour, that of the highest rank drawn in it: a line of data is never painted over by the grid.
use super::{Action, Row, Seg, graphemes, row, width};
use ratatui::style::Color;

#[derive(Clone, Default)]
struct Cell {
    dots: u32,
    rank: u8,
    symbol: Option<String>,
    style: Seg,
}

/// Over everything.
const TEXT: u8 = u8::MAX;
/// The bit of each dot, by column and row in the cell.
const DOT: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

pub struct Canvas {
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
}

impl Canvas {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self { cols, rows, cells: vec![Cell::default(); cols * rows] }
    }

    /// In dots.
    pub fn size(&self) -> (f64, f64) {
        ((self.cols * 2) as f64, (self.rows * 4) as f64)
    }

    fn cell(&mut self, col: i64, row: i64) -> Option<&mut Cell> {
        let (col, row) = (usize::try_from(col).ok()?, usize::try_from(row).ok()?);
        if col < self.cols && row < self.rows { self.cells.get_mut(row * self.cols + col) } else { None }
    }

    pub fn dot(&mut self, x: f64, y: f64, fg: Color, rank: u8, action: Option<&Action>) {
        let (x, y) = (x.round() as i64, y.round() as i64);
        let Some(cell) = self.cell(x >> 1, y >> 2) else { return };
        cell.dots |= DOT[(x & 1) as usize][(y & 3) as usize];
        if rank >= cell.rank {
            cell.rank = rank;
            cell.style.fg = Some(fg);
            if let Some(action) = action {
                cell.style.action = Some(action.clone());
            }
        }
    }

    /// One dot in `every`: grids and faint links have gaps.
    pub fn line(&mut self, from: (f64, f64), to: (f64, f64), fg: Color, rank: u8, every: usize) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let n = dx.abs().max(dy.abs()).ceil().max(1.0) as usize;
        for i in (0..=n).step_by(every) {
            let k = i as f64 / n as f64;
            self.dot(from.0 + dx * k, from.1 + dy * k, fg, rank, None);
        }
    }

    pub fn background(&mut self, col: i64, row: i64, bg: Color) {
        if let Some(cell) = self.cell(col, row) {
            cell.style.bg = Some(bg);
        }
    }

    /// `style` has the text; what falls outside is cut.
    pub fn text(&mut self, col: i64, row: i64, style: Seg) {
        let mut at = col;
        for g in graphemes(&style.text) {
            let wide = width(g);
            if let Some(cell) = self.cell(at, row).filter(|_| wide == 1) {
                let old = std::mem::take(&mut cell.style);
                cell.style =
                    Seg { bg: style.bg.or(old.bg), action: style.action.clone().or(old.action), ..style.with("") };
                (cell.symbol, cell.rank) = (Some(g.into()), TEXT);
            }
            at += wide as i64;
        }
    }

    pub fn into_rows(self) -> Vec<Row> {
        let mut rows = vec![];
        for line in self.cells.chunks(self.cols.max(1)) {
            let mut segs: Vec<Seg> = vec![];
            for cell in line {
                let text = match (&cell.symbol, cell.dots) {
                    (Some(symbol), _) => symbol.clone(),
                    (None, 0) => " ".into(),
                    (None, dots) => char::from_u32(0x2800 + dots).unwrap_or(' ').into(),
                };
                match segs.last_mut() {
                    Some(last) if last.same_style(&cell.style) => last.text.push_str(&text),
                    _ => segs.push(cell.style.with(text)),
                }
            }
            rows.push(row(segs));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::super::{plain, seg};
    use super::*;

    #[test]
    fn dots_lines_and_text_share_the_cells() {
        let mut c = Canvas::new(4, 1);
        c.line((0.0, 0.0), (7.0, 0.0), Color::Red, 1, 1);
        c.dot(0.0, 3.0, Color::Blue, 0, None);
        c.text(2, 0, seg("ab").bold());
        c.text(-1, 5, seg("out"));
        let rows = c.into_rows();
        assert_eq!(plain(&rows), ["⡉⠉ab"]);
        assert_eq!(rows[0].segs[0].fg, Some(Color::Red));
    }
}
