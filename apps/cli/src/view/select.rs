//! Text selected with the mouse in the chat.
use crate::text::{Seg, graphemes, width};
use ratatui::style::Color;

/// The row in the whole chat, and the column in its pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub row: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    pub from: Point,
    pub to: Point,
}

impl Selection {
    /// The columns of `row` in it, `to` excluded.
    pub fn columns(&self, row: usize) -> Option<(usize, usize)> {
        let (a, b) = (self.from.min(self.to), self.from.max(self.to));
        (a.row..=b.row)
            .contains(&row)
            .then_some((if row == a.row { a.col } else { 0 }, if row == b.row { b.col + 1 } else { usize::MAX }))
    }

    /// Without the borders of the bubbles and the margin the rows share.
    pub fn text(&self, segs: impl Fn(usize) -> Option<Vec<Seg>>) -> String {
        let (first, last) = (self.from.min(self.to).row, self.from.max(self.to).row);
        let mut lines = vec![];
        for row in first..=last {
            let (Some(segs), Some((from, to))) = (segs(row), self.columns(row)) else { continue };
            let mut line = String::new();
            let mut col = 0;
            for g in segs.iter().flat_map(|s| graphemes(&s.text)) {
                if (from..to).contains(&col) {
                    line.push_str(g);
                }
                col += width(g);
            }
            let border = |c: char| "▗▄▖▝▀▘".contains(c);
            if line.contains(border) && line.chars().all(|c| border(c) || c.is_whitespace()) {
                continue;
            }
            lines.push(line.trim_end().to_string());
        }
        let margin = |l: &String| l.chars().take_while(|c| *c == ' ').count();
        let shared = lines.iter().skip(1).filter(|l| !l.is_empty()).map(margin).min().unwrap_or(0);
        let cut =
            |(i, l): (usize, &String)| if i == 0 { l.trim_start() } else { l.get(shared..).unwrap_or("") }.to_string();
        lines.iter().enumerate().map(cut).collect::<Vec<_>>().join("\n").trim_matches('\n').into()
    }
}

/// Columns `from` to `to` with other colours.
pub fn highlight(segs: Vec<Seg>, (from, to): (usize, usize), bg: Color, fg: Color) -> Vec<Seg> {
    let mut out: Vec<Seg> = vec![];
    let mut col = 0;
    for s in segs {
        let mut last = None;
        for g in graphemes(&s.text) {
            let inside = (from..to).contains(&col);
            if last != Some(inside) {
                out.push(if inside { s.with("").fg(fg).bg(bg) } else { s.with("") });
                last = Some(inside);
            }
            if let Some(piece) = out.last_mut() {
                piece.text.push_str(g);
            }
            col += width(g);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::seg;

    #[test]
    fn copies_the_words_and_not_the_bubble() {
        let rows = ["  ▗▄▄▄▖", "    um  dois", "      três", "  ▝▀▀▀▘"];
        let get = |i: usize| rows.get(i).map(|r| vec![seg(*r)]);
        let s = |a: (usize, usize), b: (usize, usize)| Selection {
            from: Point { row: a.0, col: a.1 },
            to: Point { row: b.0, col: b.1 },
        };
        assert_eq!(s((3, 9), (0, 0)).text(get), "um  dois\ntrês");
        assert_eq!(s((1, 8), (1, 9)).text(get), "do");
        let painted = highlight(vec![seg("abcd")], (1, 3), Color::Red, Color::Blue);
        assert_eq!(painted.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["a", "bc", "d"]);
    }
}
