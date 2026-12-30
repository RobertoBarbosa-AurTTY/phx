//! Rows of styled text: everything on the screen is laid out as these before it is printed.
pub mod canvas;
pub mod highlight;
pub mod markdown;
pub mod widgets;

use ratatui::style::Color;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// What a click there does: `tab:2`, `copy:…` (`input/actions.rs`).
pub type Action = Arc<str>;

/// A run of text with one style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seg {
    pub text: String,
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub action: Option<Action>,
}

pub fn seg(text: impl Into<String>) -> Seg {
    Seg { text: text.into(), ..Seg::default() }
}

/// Text in a colour: what most segments are.
pub fn ink(text: impl Into<String>, fg: Color) -> Seg {
    seg(text).fg(fg)
}

pub fn spaces(n: usize) -> Seg {
    seg(" ".repeat(n))
}

impl Seg {
    pub fn fg(self, fg: Color) -> Self {
        Self { fg: Some(fg), ..self }
    }
    pub fn bg(self, bg: impl Into<Option<Color>>) -> Self {
        Self { bg: bg.into(), ..self }
    }
    pub fn bold(self) -> Self {
        self.bold_if(true)
    }
    pub fn bold_if(self, bold: bool) -> Self {
        Self { bold, ..self }
    }
    pub fn italic(self) -> Self {
        Self { italic: true, ..self }
    }
    pub fn underline(self) -> Self {
        Self { underline: true, ..self }
    }
    pub fn action(self, action: impl Into<Action>) -> Self {
        Self { action: Some(action.into()), ..self }
    }
    /// The same style with another text.
    pub fn with(&self, text: impl Into<String>) -> Self {
        Self { text: text.into(), ..self.clone() }
    }
    fn same_style(&self, other: &Self) -> bool {
        let style = |s: &Self| (s.fg, s.bg, s.bold, s.italic, s.underline, s.strike);
        style(self) == style(other) && self.action == other.action
    }
}

/// One row of the screen. `bg` fills whatever the segments leave empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub segs: Vec<Seg>,
    pub bg: Option<Color>,
    /// A click anywhere in it.
    pub action: Option<Action>,
}

pub fn row(segs: Vec<Seg>) -> Row {
    Row { segs, ..Row::default() }
}

pub fn blank() -> Row {
    Row::default()
}

impl Row {
    pub fn bg(self, bg: impl Into<Option<Color>>) -> Self {
        Self { bg: bg.into(), ..self }
    }
    pub fn action(self, action: impl Into<Action>) -> Self {
        Self { action: Some(action.into()), ..self }
    }
    /// The segments with the background of the row (or `bg`), to go inside another row.
    pub fn filled(self, bg: Option<Color>) -> Vec<Seg> {
        let bg = self.bg.or(bg);
        paint(self.segs, bg)
    }
}

/// `bg` where there is none.
pub fn paint(segs: Vec<Seg>, bg: Option<Color>) -> Vec<Seg> {
    segs.into_iter().map(|s| Seg { bg: s.bg.or(bg), ..s }).collect()
}

pub fn graphemes(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    text.graphemes(true)
}

pub fn width(text: &str) -> usize {
    text.width()
}

pub fn width_of(segs: &[Seg]) -> usize {
    segs.iter().map(|s| width(&s.text)).sum()
}

/// Text of others, safe to print. The emoji selector makes terminals disagree about widths.
pub fn sanitize(text: &str) -> String {
    phx_base::text::sanitize(&text.replace("\r\n", "\n").replace('\r', "\n")).replace('\u{FE0F}', "")
}

/// In one line, safe to print.
pub fn one_line(text: &str) -> String {
    sanitize(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text cut to `max` columns, with `…` when something was cut.
pub fn cut(text: &str, max: usize) -> String {
    truncate(vec![seg(text)], max).into_iter().map(|s| s.text).collect()
}

/// Exactly `cols` columns, the text at the left.
pub fn left(text: &str, cols: usize) -> String {
    let mut text = cut(text, cols);
    text.push_str(&" ".repeat(cols - width(&text)));
    text
}

/// At least `cols` columns, the text at the right.
pub fn right(text: &str, cols: usize) -> String {
    format!("{}{text}", " ".repeat(cols.saturating_sub(width(text))))
}

pub fn truncate(segs: Vec<Seg>, max: usize) -> Vec<Seg> {
    if width_of(&segs) <= max {
        return segs;
    }
    if max == 0 {
        return vec![];
    }
    let (room, mut used, mut out) = (max - 1, 0, vec![]);
    for s in segs {
        let mut text = String::new();
        let mut whole = true;
        for g in graphemes(&s.text) {
            if used + width(g) > room {
                whole = false;
                break;
            }
            text.push_str(g);
            used += width(g);
        }
        if !text.is_empty() {
            out.push(s.with(text));
        }
        if !whole || used >= room {
            out.push(s.with("…"));
            return out;
        }
    }
    out
}

/// Exactly `cols` columns.
pub fn fit(segs: Vec<Seg>, cols: usize, bg: impl Into<Option<Color>>) -> Vec<Seg> {
    let mut segs = truncate(segs, cols);
    let pad = cols - width_of(&segs);
    if pad > 0 {
        segs.push(spaces(pad).bg(bg));
    }
    segs
}

/// `left` at the start and `right` against the end, with one column between them at least; `left` is cut to fit.
pub fn spread(left: Vec<Seg>, right: Vec<Seg>, cols: usize, bg: impl Into<Option<Color>>) -> Vec<Seg> {
    let bg = bg.into();
    let mut segs = fit(left, cols.saturating_sub(width_of(&right) + 1), bg);
    segs.push(seg(" ").bg(bg));
    segs.extend(right);
    segs
}

/// Splits in words, runs of spaces and line breaks.
fn tokens(text: &str) -> Vec<&str> {
    let kind = |c: char| match c {
        '\n' => 0,
        ' ' => 1,
        _ => 2,
    };
    let mut out = vec![];
    let mut from = 0;
    let mut last = None;
    for (i, c) in text.char_indices() {
        let now = kind(c);
        if i > 0 && (last != Some(now) || now == 0) {
            out.push(&text[from..i]);
            from = i;
        }
        last = Some(now);
    }
    if from < text.len() {
        out.push(&text[from..]);
    }
    out
}

/// Lines of at most `cols` columns, broken between words.
pub fn wrap(segs: &[Seg], cols: usize) -> Vec<Vec<Seg>> {
    let limit = cols.max(1);
    let mut lines: Vec<Vec<Seg>> = vec![];
    let mut line: Vec<Seg> = vec![];
    let mut used = 0;
    let append = |line: &mut Vec<Seg>, s: &Seg, text: &str| match line.last_mut() {
        Some(last) if last.same_style(s) => last.text.push_str(text),
        _ => line.push(s.with(text)),
    };
    for s in segs {
        for token in tokens(&s.text) {
            let wide = width(token);
            if token == "\n" {
                lines.push(std::mem::take(&mut line));
                used = 0;
            } else if token.starts_with(' ') {
                if used == 0 && !lines.is_empty() {
                    continue;
                }
                if used + wide <= limit {
                    append(&mut line, s, token);
                    used += wide;
                } else {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                }
            } else if wide > limit {
                for g in graphemes(token) {
                    if used + width(g) > limit {
                        lines.push(std::mem::take(&mut line));
                        used = 0;
                    }
                    append(&mut line, s, g);
                    used += width(g);
                }
            } else {
                if used + wide > limit {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                }
                append(&mut line, s, token);
                used += wide;
            }
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    for line in &mut lines {
        while let Some(last) = line.last_mut() {
            last.text.truncate(last.text.trim_end_matches(' ').len());
            if !last.text.is_empty() {
                break;
            }
            line.pop();
        }
    }
    lines
}

/// Wrapped, with `first` before the first line and `rest` before the others.
pub fn wrap_with(segs: &[Seg], cols: usize, first: &[Seg], rest: &[Seg]) -> Vec<Row> {
    let indent = width_of(first).max(width_of(rest));
    let lines = wrap(segs, cols.saturating_sub(indent));
    let with =
        |(i, line): (usize, Vec<Seg>)| row(if i == 0 { first } else { rest }.iter().cloned().chain(line).collect());
    lines.into_iter().enumerate().map(with).collect()
}

pub fn wrap_rows(segs: &[Seg], cols: usize) -> Vec<Row> {
    wrap(segs, cols).into_iter().map(row).collect()
}

#[cfg(test)]
pub fn plain(rows: &[Row]) -> Vec<String> {
    rows.iter().map(|r| r.segs.iter().map(|s| s.text.as_str()).collect::<String>().trim_end().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_between_words_and_breaks_the_long_ones() {
        assert_eq!(
            plain(&wrap_rows(&[seg("one two  three\n\nabcdefghij")], 7)),
            ["one two", "three", "", "abcdefg", "hij"]
        );
        let hanging = wrap_with(&[seg("a b c d")], 5, &[seg("• ")], &[seg("  ")]);
        assert_eq!(plain(&hanging), ["• a b", "  c d"]);
    }

    #[test]
    fn cuts_by_columns_not_by_letters() {
        assert_eq!((cut("日本語", 5), cut("abc", 3), cut("abcd", 3)), ("日本…".into(), "abc".into(), "ab…".into()));
        assert_eq!(width_of(&fit(vec![seg("日本語")], 4, None)), 4);
        assert_eq!(plain(&[row(spread(vec![seg("left")], vec![seg("r")], 5, None))]), ["le… r"]);
    }

    #[test]
    fn nothing_a_terminal_would_obey() {
        assert_eq!(sanitize("a\r\nb\x1b]52;c;x\x07\x1b[2J"), "a\nb");
    }
}
