//! The code around a place a log or an answer points at.
use super::{Look, button};
use crate::icons::I;
use crate::text::highlight::highlight;
use crate::text::{Row, blank, fit, ink, paint, row, sanitize};
use crate::view::code::lang_of;
use phx_base::paths;
use std::path::Path;

pub fn rows(path: &Path, line: usize, look: &Look) -> Vec<Row> {
    let t = look.t;
    let wide = look.cols.saturating_sub(6).min(120);
    let inner = wide - 4;
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let count = text.lines().count();
    let around = (look.height.saturating_sub(10) / 2).max(4);
    let (from, to) = (line.saturating_sub(around).max(1), (line + around).min(count));
    let digits = to.to_string().len();
    let lang = lang_of(&path.to_string_lossy());
    let one = |(i, code): (usize, &str)| {
        let here = i + 1 == line;
        let bg = if here { t.warn_bg } else { t.code_bg };
        let number = format!("{}{:>digits$}  ", if here { "▶" } else { " " }, i + 1);
        let segs =
            [vec![ink(number, if here { t.yellow } else { t.dim })], highlight(&sanitize(code), &lang, t)].concat();
        row(paint(fit(segs, inner, bg), Some(bg)))
    };
    let mut body: Vec<Row> = text.lines().enumerate().take(to).skip(from - 1).map(one).collect();
    if count == 0 {
        body.push(row(vec![ink("couldn't read the file", t.red)]));
    }
    body.push(blank());
    body.push(row(vec![
        button(format!(" {} mention in chat ", I.chat), t.accent, "srcmention".into(), t),
        ink("   ⏎ / @ mention · esc close", t.dim),
    ]));
    let name = paths::relative_to(look.state.tab.cwd.as_ref(), path);
    look.boxed(&format!("{name}:{line}"), body, wide)
}
