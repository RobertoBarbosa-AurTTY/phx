//! The book reader, over the whole window: two pages side by side when there is room, or the list of the books.
use super::Look;
use crate::text::{Row, Seg, blank, fit, ink, row, sanitize, seg, spaces, width, width_of, wrap};
use crate::view::chrome::list;
use phx_pages::library::{self, Book};
use ratatui::style::Color;

/// Between two pages: "  │  ".
const GUTTER: usize = 5;
/// Longer lines are tiring to read.
const MAX_COLUMN: usize = 96;
/// With less than this, one page at a time.
const MIN_COLUMN: usize = 56;
/// The rows around the text: header, rule, numbers, a blank and the buttons.
const AROUND: usize = 5;

/// No page open: the list of the books.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reader {
    pub open: Option<Open>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    pub book: Book,
    /// The one at the left.
    pub page: u32,
    pub scroll: usize,
    /// The text of the pages on screen, or why there is none.
    texts: Vec<Result<String, String>>,
}

pub struct Layout {
    column: usize,
    margin: usize,
    pub room: usize,
    /// Pages side by side.
    pub pages: u32,
}

impl Layout {
    pub fn new(cols: usize, height: usize) -> Self {
        let room = cols.saturating_sub(4).max(20);
        let half = (room - GUTTER) / 2;
        let two = half >= MIN_COLUMN;
        let column = if two { half.min(MAX_COLUMN) } else { room.min(MAX_COLUMN + 4) };
        let width = if two { column * 2 + GUTTER } else { column };
        Self {
            column,
            margin: (room - width) / 2,
            room: height.saturating_sub(AROUND).max(3),
            pages: if two { 2 } else { 1 },
        }
    }

    fn width(&self) -> usize {
        self.column * self.pages as usize + GUTTER * (self.pages as usize - 1)
    }
}

/// Wrapped; blank lines together are one.
fn lines(text: &str, cols: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in sanitize(text).trim().lines() {
        if !line.trim().is_empty() {
            out.extend(wrap(&[seg(line)], cols).into_iter().map(|l| l.into_iter().map(|s| s.text).collect::<String>()));
        } else if out.last().is_some_and(|l| !l.is_empty()) {
            out.push(String::new());
        }
    }
    out
}

impl Open {
    pub fn at(book: Book, page: u32) -> Self {
        let page = page.clamp(1, book.pages.max(1));
        let text = |p| library::text(&book.slug, p).map_err(|e| e.to_string());
        let texts = (page..=(page + 1).min(book.pages.max(page))).map(text).collect();
        Self { book, page, scroll: 0, texts }
    }

    /// `by` pages on, or back.
    pub fn turn(&mut self, by: i64) -> bool {
        let page = (i64::from(self.page) + by).clamp(1, i64::from(self.book.pages.max(1))) as u32;
        let moved = page != self.page;
        if moved {
            *self = Self::at(self.book.clone(), page);
        }
        moved
    }

    fn columns(&self, l: &Layout) -> Vec<Result<Vec<String>, &str>> {
        let shown = self.texts.iter().take(l.pages as usize);
        shown.map(|t| t.as_ref().map(|t| lines(t, l.column)).map_err(String::as_str)).collect()
    }

    pub fn max_scroll(&self, l: &Layout) -> usize {
        let longest = self.columns(l).iter().map(|c| c.as_ref().map_or(1, Vec::len)).max();
        longest.unwrap_or(0).saturating_sub(l.room)
    }

    /// The citations of the pages on screen.
    pub fn citation(&self, l: &Layout) -> String {
        let last = (self.page + l.pages - 1).min(self.book.pages);
        (self.page..=last).map(|p| format!("library:{}#p{p}", self.book.slug)).collect::<Vec<_>>().join(" ")
    }
}

fn button(text: &str, action: &str, on: bool, look: &Look) -> [Seg; 2] {
    let t = look.t;
    let label = format!(" {text} ");
    [if on { ink(label, t.bg).bg(t.accent).bold().action(action) } else { ink(label, t.dim).bg(t.selected) }, seg("  ")]
}

fn centered(text: &str, cols: usize, color: Color) -> [Seg; 3] {
    let free = cols.saturating_sub(width(text));
    [spaces(free / 2), ink(text, color), spaces(free - free / 2)]
}

pub fn rows(reader: &Reader, look: &Look) -> Vec<Row> {
    let t = look.t;
    let Some(open) = &reader.open else {
        let wide = look.cols.saturating_sub(4).clamp(30, 100);
        let items: Vec<_> = look.books.iter().map(|b| (b.title.clone(), format!("{} p.", b.pages))).collect();
        let mut body = list(&items, look.index, wide - 4, look.height.saturating_sub(8).max(3), "readerbook", t);
        if items.is_empty() {
            body.push(row(vec![ink("No book yet: add one in phx-desktop, in the library.", t.dim)]));
        }
        body.extend([blank(), row(vec![ink("↑↓ choose · ⏎ open · esc back to the chat", t.dim)])]);
        return [vec![blank(), blank()], look.boxed("library", body, wide)].concat();
    };
    let l = Layout::new(look.cols, look.height);
    let margin = |segs: Vec<Seg>| row([vec![spaces(l.margin)], segs].concat());
    let columns = open.columns(&l);
    let longest = columns.iter().map(|c| c.as_ref().map_or(1, Vec::len)).max().unwrap_or(0);
    let scroll = open.scroll.min(open.max_scroll(&l));
    let total = open.book.pages;

    let mut title = vec![ink(&open.book.title, t.accent).bold()];
    if !open.book.author.is_empty() {
        title.push(ink(format!(" · {}", open.book.author), t.dim));
    }
    let place = match columns.len() {
        2 => format!("pages {}–{} of {total}", open.page, open.page + 1),
        _ => format!("page {} of {total}", open.page),
    };
    let mut place = vec![ink(place, t.accent).bold()];
    if longest > l.room {
        place.push(ink(format!(" · lines {}–{} of {longest}", scroll + 1, (scroll + l.room).min(longest)), t.dim));
    }
    let title = fit(title, l.width().saturating_sub(width_of(&place)).max(10), None);
    let mut rows = vec![margin([title, place].concat()), margin(vec![ink("─".repeat(l.width()), t.line)])];
    for i in 0..l.room {
        let mut segs = vec![];
        for (c, column) in columns.iter().enumerate() {
            if c > 0 {
                segs.push(ink("  │  ", t.line));
            }
            let cell = match column {
                Err(why) if i == 0 => ink(*why, t.red),
                Ok(lines) if i == 0 && lines.is_empty() => ink("(page without text: a figure or a blank page)", t.dim),
                Ok(lines) => ink(lines.get(scroll + i).map_or("", String::as_str), t.text),
                Err(_) => seg(""),
            };
            segs.extend(fit(vec![cell], l.column, None));
        }
        rows.push(margin(segs));
    }
    let mut numbers = vec![];
    for c in 0..columns.len() {
        if c > 0 {
            numbers.push(spaces(GUTTER));
        }
        numbers.extend(centered(&format!("— {} —", open.page as usize + c), l.column, t.dim));
    }
    let mut foot = button("◀ prev", "readerprev", open.page > 1, look).to_vec();
    foot.extend(button("next ▶", "readernext", open.page + l.pages <= total, look));
    foot.extend(button("mention in chat", "readermention", true, look));
    let turns = if l.pages > 1 { "pages" } else { "page" };
    foot.push(ink(format!("←→ {turns} · ↑↓ read on · b books · esc back to the chat"), t.dim));
    rows.extend([margin(numbers), blank(), margin(foot)]);
    rows
}
