//! The Markdown models write, as rows.
use super::highlight::highlight;
use super::{Row, Seg, blank, ink, row, sanitize, seg, spaces, spread, widgets, width_of, wrap_rows, wrap_with};
use crate::icons::I;
use crate::theme::Theme;
use fancy_regex::Regex as Fancy;
use phx_domain::fences::{fence, is_widget};
use ratatui::style::Color;
use regex::Regex;
use std::sync::LazyLock;

/// Draws a picture the text shows: its alternative text and its path.
pub type Pictures<'a> = &'a dyn Fn(&str, &str, usize) -> Vec<Row>;

#[derive(Default)]
pub struct Options<'a> {
    /// Of the message: each block of code gets buttons, `copy:<id>:<n>` and `cedit:block:<id>:<n>`.
    pub id: Option<&'a str>,
    /// The button that says "copied" now.
    pub copied: Option<&'a str>,
    /// The code editor, in the place of block `n`.
    pub editing: Option<(usize, Vec<Row>)>,
    pub pictures: Option<Pictures<'a>>,
}

static IMAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"!\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)"#).expect("a constant pattern"));

fn is_rule(line: &str) -> bool {
    let mut marks = line.chars().filter(|c| !c.is_whitespace());
    let Some(first) = marks.next().filter(|c| "-*_".contains(*c)) else { return false };
    let rest: Vec<char> = marks.collect();
    rest.len() >= 2 && rest.iter().all(|c| *c == first)
}

/// A blank row before what comes next, unless there is one.
fn gap(rows: &mut Vec<Row>) {
    if rows.last().is_some_and(|r| !r.segs.is_empty()) {
        rows.push(blank());
    }
}

pub fn markdown(source: &str, cols: usize, t: &Theme, o: &Options) -> Vec<Row> {
    static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(#{1,6})\s+(.*)$").expect("a constant pattern"));
    static BULLET: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\s*)([-*+]|\d+[.)])\s+(.*)$").expect("a constant pattern"));
    static ONLY_IMAGES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(!\[[^\]]*\]\([^)]+\)\s*)+$").expect("a constant pattern"));
    let source = sanitize(source);
    let lines: Vec<&str> = source.split('\n').collect();
    let mut rows: Vec<Row> = vec![];
    let (mut i, mut blocks) = (0, 0);
    let base = seg("").fg(t.text);
    let strong = seg("").fg(t.white).bold();
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if let Some((mark, lang)) = fence(line) {
            let from = i;
            while i < lines.len() && !lines[i].trim_start().starts_with(mark) {
                i += 1;
            }
            let code = &lines[from..i];
            i += 1;
            gap(&mut rows);
            if is_widget(lang) {
                let draw = if lang.eq_ignore_ascii_case("progress") { widgets::progress } else { widgets::chart };
                rows.extend(draw(code, cols, t));
            } else {
                let n = blocks;
                blocks += 1;
                match &o.editing {
                    Some((at, editor)) if *at == n => rows.extend(editor.iter().cloned()),
                    _ => {
                        let buttons = o.id.map(|id| (format!("copy:{id}:{n}"), Some(format!("cedit:block:{id}:{n}"))));
                        rows.extend(code_block(code, lang, cols, t, buttons, o.copied));
                    }
                }
            }
            if lines.get(i).is_some_and(|l| !l.trim().is_empty()) {
                rows.push(blank());
            }
        } else if line.trim().is_empty() {
            gap(&mut rows);
        } else if let Some(m) = HEADING.captures(line) {
            gap(&mut rows);
            match m[1].len() {
                1 => {
                    let title = inline(&m[2], t, &seg("").fg(t.accent).bold());
                    let under = (width_of(&title) + 2).min(cols);
                    rows.extend(wrap_rows(&title, cols));
                    rows.push(row(vec![ink("━".repeat(under), t.accent)]));
                }
                2 => rows.extend(wrap_with(&inline(&m[2], t, &strong), cols, &[ink("▍ ", t.accent)], &[seg("  ")])),
                _ => rows.extend(wrap_rows(&inline(&m[2], t, &strong), cols)),
            }
        } else if is_rule(line) {
            rows.push(row(vec![ink("─".repeat(cols.max(1)), t.line)]));
        } else if let Some(m) = BULLET.captures(line) {
            let pad = m[1].len() / 2 * 2;
            let (mark, body) = match (&m[3], m[2].starts_with(|c: char| c.is_ascii_digit())) {
                (b, _) if b.starts_with("[ ] ") => ("☐ ".to_string(), b[4..].trim_start()),
                (b, _) if b.starts_with("[x] ") || b.starts_with("[X] ") => ("☑ ".to_string(), b[4..].trim_start()),
                (b, true) => (format!("{} ", &m[2]), b),
                (b, false) => ("• ".to_string(), b),
            };
            let under = spaces(pad + super::width(&mark));
            rows.extend(wrap_with(&inline(body, t, &base), cols, &[spaces(pad), ink(mark, t.accent)], &[under]));
        } else if line.starts_with('>') {
            let from = i - 1;
            while lines.get(i).is_some_and(|l| l.starts_with('>')) {
                i += 1;
            }
            rows.extend(quote(&lines[from..i], cols, t));
        } else if line.trim_start().starts_with('|') {
            let from = i - 1;
            while lines.get(i).is_some_and(|l| l.trim_start().starts_with('|')) {
                i += 1;
            }
            let cell = |text: &str, header: bool| inline(text, t, if header { &strong } else { &base });
            rows.extend(widgets::table(&lines[from..i], cols, t, cell));
        } else if let Some(draw) = o.pictures.filter(|_| ONLY_IMAGES.is_match(line)) {
            gap(&mut rows);
            for m in IMAGE.captures_iter(line) {
                rows.extend(draw(&m[1], &m[2], cols));
            }
        } else if let Some(usage) = widgets::usage(line, cols, t) {
            gap(&mut rows);
            rows.extend(usage);
        } else if let Some(share) = widgets::share(line, cols, t) {
            rows.push(share);
        } else {
            rows.extend(wrap_rows(&inline(line, t, &base), cols));
        }
    }
    while rows.last().is_some_and(|r| r.segs.is_empty()) {
        rows.pop();
    }
    rows
}

/// `> …`, or a callout: `> [!TIP]`.
fn quote(lines: &[&str], cols: usize, t: &Theme) -> Vec<Row> {
    let text = |l: &&str| l[1..].strip_prefix(' ').unwrap_or(&l[1..]).to_string();
    let mut lines: Vec<String> = lines.iter().map(text).collect();
    let kind = lines[0].strip_prefix("[!").and_then(|l| l.split_once(']'));
    let callout = kind.and_then(|(name, rest)| {
        let (icon, label, color) = match name.to_uppercase().as_str() {
            "NOTE" => ("ℹ", "Note", t.blue),
            "TIP" => ("✦", "Tip", t.green),
            "IMPORTANT" => ("◆", "Important", t.purple),
            "WARNING" => ("⚠", "Warning", t.yellow),
            "CAUTION" => ("✗", "Caution", t.red),
            _ => return None,
        };
        Some((icon, label, color, rest.trim().to_string()))
    });
    let Some((icon, label, color, rest)) = callout else {
        let quiet = seg("").fg(t.dim).italic();
        let bar = [ink("│ ", t.line)];
        return lines.iter().flat_map(|l| wrap_with(&inline(l, t, &quiet), cols, &bar, &bar)).collect();
    };
    if rest.is_empty() {
        lines.remove(0);
    } else {
        lines[0] = rest;
    }
    let bar = ink("▌ ", color);
    let mut rows = vec![row(vec![bar.clone(), ink(format!("{icon} {label}"), color).bold()])];
    let bar = [bar];
    for l in &lines {
        rows.extend(wrap_with(&inline(l, t, &seg("").fg(t.text)), cols, &bar, &bar));
    }
    rows.into_iter().map(|r| r.bg(t.tool_bg)).collect()
}

/// `buttons`: the ids to copy it and, when it can be, to edit it.
pub fn code_block(
    code: &[&str],
    lang: &str,
    cols: usize,
    t: &Theme,
    buttons: Option<(String, Option<String>)>,
    copied: Option<&str>,
) -> Vec<Row> {
    let label = vec![ink(format!(" {}", if lang.is_empty() { "code" } else { lang }), t.dim)];
    let mut right = vec![];
    if let Some((copy, edit)) = buttons {
        if let Some(edit) = edit {
            right.extend([ink(format!("{} edit", I.edit), t.blue).action(edit), seg("   ")]);
        }
        let done = copied == Some(copy.as_str());
        let (text, color) =
            if done { (format!("{} copied ", I.check), t.green) } else { (format!("{} copy ", I.copy), t.accent) };
        right.push(ink(text, color).action(copy));
    }
    let mut rows = vec![row(spread(label, right, cols, None)).bg(t.tool_bg)];
    for line in if code.is_empty() { &[""][..] } else { code } {
        let segs = if line.is_empty() { vec![seg(" ")] } else { highlight(line, lang, t) };
        rows.extend(wrap_with(&segs, cols, &[seg(" ")], &[seg(" ")]).into_iter().map(|r| r.bg(t.code_bg)));
    }
    rows
}

pub fn looks_like_image(path: &str) -> bool {
    let path = path.split(['?', '#']).next().unwrap_or_default().to_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"].iter().any(|e| path.ends_with(e))
}

/// **bold**, *italic*, `code`, [link](url), ![image](path), ~~strike~~. `base` has the style of the rest.
pub fn inline(text: &str, t: &Theme, base: &Seg) -> Vec<Seg> {
    static MARK: LazyLock<Fancy> = LazyLock::new(|| {
        Fancy::new(r"\*\*[^*]+\*\*|__[^_]+__|`[^`]+`|!\[[^\]]*\]\([^)]+\)|\[[^\]]+\]\([^)]+\)|~~[^~]+~~|(?<![\w*])\*[^*\s][^*]*\*(?!\w)")
            .expect("a constant pattern")
    });
    let link = |text: String, color: Color| Seg { underline: true, ..base.with(text).fg(color) };
    let mut segs = vec![];
    let mut last = 0;
    for m in MARK.find_iter(text).flatten() {
        if m.start() > last {
            segs.push(base.with(&text[last..m.start()]));
        }
        last = m.end();
        let token = m.as_str();
        let inside = |n: usize| &token[n..token.len() - n];
        segs.push(if token.starts_with("**") || token.starts_with("__") {
            let color = if base.fg == Some(t.text) { t.white } else { base.fg.unwrap_or(t.white) };
            base.with(inside(2)).fg(color).bold()
        } else if token.starts_with('`') {
            let code = inside(1);
            if looks_like_image(code) && !code.contains(char::is_whitespace) {
                link(code.into(), t.yellow).action(format!("img:{code}"))
            } else {
                base.with(code).fg(t.yellow)
            }
        } else if let Some(m) = IMAGE.captures(token) {
            let name = if m[1].is_empty() { m[2].rsplit('/').next().unwrap_or("image") } else { &m[1] };
            link(format!("{} {name}", I.image), t.blue).action(format!("img:{}", &m[2]))
        } else if let Some(name) = token.strip_prefix('[') {
            link(name.split(']').next().unwrap_or_default().into(), t.blue)
        } else if token.starts_with("~~") {
            Seg { strike: true, ..base.with(inside(2)) }
        } else {
            base.with(token.trim_matches('*')).italic()
        });
    }
    if last < text.len() {
        segs.push(base.with(&text[last..]));
    }
    segs
}

#[cfg(test)]
mod tests {
    use super::super::plain;
    use super::*;
    use crate::theme::THEMES;

    fn draw(text: &str, cols: usize) -> Vec<String> {
        plain(&markdown(text, cols, &THEMES[0], &Options::default()))
    }

    #[test]
    fn blocks() {
        assert_eq!(draw("# Oi\ntexto", 20), ["Oi", "━━━━", "texto"]);
        assert_eq!(draw("- a\n  - [x] b\n1. c", 20), ["• a", "  ☑ b", "1. c"]);
        assert_eq!(draw("a\n\n\n---\n> [!TIP]\n> faça", 10), ["a", "", "─".repeat(10).as_str(), "▌ ✦ Tip", "▌ faça"]);
        assert_eq!(draw("x\n```rs\nfn a() {}\n```\ny", 20), ["x", "", " rs", " fn a() {}", "", "y"]);
    }

    #[test]
    fn inline_styles_leave_plain_asterisks_alone() {
        let t = &THEMES[0];
        let segs = inline("a **b** 2*3*4 *c* `d` [e](http://x)", t, &seg("").fg(t.text));
        let text: Vec<&str> = segs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(text, ["a ", "b", " 2*3*4 ", "c", " ", "d", " ", "e"]);
        assert!(segs[1].bold && segs[3].italic && segs[7].underline);
    }
}
