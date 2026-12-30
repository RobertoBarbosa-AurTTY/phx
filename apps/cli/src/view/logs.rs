//! The panel of logs under the chat: the entries, or one of them whole.
use crate::icons::I;
use crate::links::Links;
use crate::text::{Row, Seg, fit, ink, paint, row, sanitize, seg, spread, wrap};
use crate::theme::Theme;
use phx_engine::logs::Level;
use phx_engine::wire::{LogLine, LogsInfo};

/// Lines of a long entry in the list; the rest is in its detail.
const PREVIEW: usize = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogsView {
    pub errors_only: bool,
    /// The first line of an entry.
    pub selected: Option<u64>,
    /// Lines scrolled up from the end; 0 follows it.
    pub scroll: usize,
    pub detail: Option<Detail>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    pub line: u64,
    pub text: String,
    pub scroll: usize,
}

pub struct Printed<'a> {
    line: &'a LogLine,
    /// The first line of its entry.
    pub start: u64,
    /// Which entry it is, for the alternate backgrounds.
    nth: usize,
    level: Level,
    /// Lines of the entry not shown, in the row that says so.
    more: usize,
}

pub fn printed(lines: &[LogLine], errors_only: bool) -> Vec<Printed<'_>> {
    let mut out = vec![];
    for (nth, entry) in lines
        .chunk_by(|a, b| a.entry == b.entry)
        .map(|e| (e, level_of(e)))
        .filter(|(_, l)| !errors_only || *l != Level::Info)
        .enumerate()
    {
        let (entry, level) = entry;
        let one = |line, more| Printed { line, start: entry[0].id, nth, level, more };
        out.extend(entry.iter().take(PREVIEW).map(|l| one(l, 0)));
        if entry.len() > PREVIEW {
            out.push(one(&entry[0], entry.len() - PREVIEW));
        }
    }
    out
}

fn level_of(entry: &[LogLine]) -> Level {
    let any = |level| entry.iter().any(|l| l.level == level);
    if any(Level::Error) {
        Level::Error
    } else if any(Level::Warn) {
        Level::Warn
    } else {
        Level::Info
    }
}

/// JSON in a line opens in many; what comes before it stays above.
fn open_json(line: &str) -> Vec<String> {
    let found = line.find('{').and_then(|at| {
        let value: serde_json::Value = serde_json::from_str(&line[at..]).ok()?;
        Some((line[..at].trim_end(), serde_json::to_string_pretty(&value).ok()?))
    });
    let Some((before, json)) = found else { return vec![line.into()] };
    let before = (!before.is_empty()).then(|| before.to_string());
    before.into_iter().chain(json.lines().map(Into::into)).collect()
}

fn filled(mut rows: Vec<Row>, height: usize, t: &Theme) -> Vec<Row> {
    rows.resize(height, row(vec![]).bg(t.code_bg));
    rows
}

pub fn rows(
    info: &LogsInfo,
    lines: &[LogLine],
    view: &LogsView,
    focused: bool,
    (cols, height): (usize, usize),
    t: &Theme,
    links: &Links,
) -> Vec<Row> {
    if let Some(detail) = &view.detail {
        return detail_rows(detail, lines, cols, height, t, links);
    }
    let button = |text: String, bg| ink(text, t.bg).bg(bg).bold();
    let mut head = vec![
        ink(
            format!(" {} {} ", I.console, if info.tests { "tests" } else { "logs" }),
            if focused { t.accent } else { t.white },
        )
        .bold(),
    ];
    let errors = lines.iter().filter(|l| l.level == Level::Error).count();
    match (info.tests, info.score) {
        (false, _) => {}
        (true, Some(s)) => {
            head.push(ink(format!("✓ {} ", s.pass), t.green).bold());
            head.push(ink(format!("✗ {}  ", s.fail), if s.fail > 0 { t.red } else { t.dim }).bold());
        }
        (true, None) => head.push(ink(if info.live { "running…  " } else { "no scoreboard  " }, t.yellow)),
    }
    head.push(ink(&info.spec, t.text));
    head.push(if info.live { ink("  ● live", t.green) } else { ink("  ○ stopped", t.dim) });
    head.push(ink(format!("  {} lines", lines.len()), t.dim));
    if errors > 0 && !info.tests {
        head.push(ink(format!(" · {} {errors} errors", I.error), t.red));
    }
    let failing = info.score.is_some_and(|s| s.fail > 0);
    let buttons = vec![
        ink(format!(" {} errors only ", I.filter), if view.errors_only { t.yellow } else { t.dim })
            .action("logs:errors"),
        seg(" "),
        if info.tests {
            button(format!(" {} fix ", I.bug), if failing { t.red } else { t.line }).action("logs:fix")
        } else {
            button(format!(" {} investigate ", I.bug), t.accent).action("logs:investigate")
        },
        seg(" "),
        ink(format!(" {}", I.trash), t.red).action("logs:clear"),
        ink(" clear ", t.dim).action("logs:clear"),
        ink(format!(" {} ", I.close), t.red).bold().action("logs:close"),
    ];
    let mut rows = vec![row(spread(head, buttons, cols, None)).bg(t.tool_bg)];

    let list = printed(lines, view.errors_only);
    let end = list.len().saturating_sub(view.scroll);
    let start = end.saturating_sub(height.saturating_sub(1).max(1));
    for p in &list[start..end] {
        let selected = view.selected == Some(p.start);
        let bg = match (selected, p.nth % 2) {
            (true, _) => t.selected,
            (_, 1) => t.panel,
            _ => t.code_bg,
        };
        let bar = if selected {
            ink("▌▶", t.accent)
        } else {
            ink("▌ ", if p.level == Level::Info { t.line } else { color(p.level, t) })
        };
        let segs = if p.more > 0 {
            vec![bar, ink(format!("  … +{} lines · click to see all", p.more), t.dim).italic()]
        } else {
            let text = if p.line.level == Level::Info { t.dim } else { color(p.line.level, t) };
            links.mark(vec![bar, ink(sanitize(&p.line.text), text)])
        };
        rows.push(row(paint(fit(segs, cols, bg), Some(bg))).bg(bg).action(format!("logs:sel:{}", p.start)));
    }
    if list.is_empty() {
        let text = if view.errors_only { "  no errors or warnings yet" } else { "  waiting for output…" };
        rows.push(row(vec![ink(text, t.dim).italic()]).bg(t.code_bg));
    }
    filled(rows, height, t)
}

fn color(level: Level, t: &Theme) -> ratatui::style::Color {
    match level {
        Level::Error => t.red,
        Level::Warn => t.yellow,
        Level::Info | Level::Stack => t.text,
    }
}

fn detail_lines(detail: &Detail, cols: usize, t: &Theme, links: &Links) -> Vec<Vec<Seg>> {
    let lines = detail.text.lines().flat_map(open_json);
    lines
        .flat_map(|l| {
            wrap(&links.mark(vec![ink(if l.is_empty() { " ".into() } else { sanitize(&l) }, t.text)]), cols - 2)
        })
        .collect()
}

fn detail_rows(detail: &Detail, lines: &[LogLine], cols: usize, height: usize, t: &Theme, links: &Links) -> Vec<Row> {
    let at = lines.iter().position(|l| l.id == detail.line);
    let level = at.map_or(Level::Info, |i| lines[i].level);
    let name = match level {
        Level::Error => "error",
        Level::Warn => "warn",
        Level::Info => "info",
        Level::Stack => "stack",
    };
    let place = at.map(|i| format!("  line {} of {}", i + 1, lines.len())).unwrap_or_default();
    let head = vec![
        ink(format!(" {} detail ", I.console), t.accent).bold(),
        ink(name, color(level, t)).bold(),
        ink(format!("{place}  · ↑↓ scroll · esc back"), t.dim),
    ];
    let buttons = vec![
        ink(format!(" {} investigate ", I.bug), t.bg).bg(t.accent).bold().action("logs:investigate"),
        seg(" "),
        ink(" copy ", t.bg).bg(t.line).bold().action("logs:copy"),
        seg(" "),
        ink(" ← back ", t.text).action("logs:back"),
    ];
    let mut rows = vec![row(spread(head, buttons, cols, None)).bg(t.tool_bg)];
    let body = detail_lines(detail, cols, t, links);
    let room = height.saturating_sub(1).max(1);
    let start = detail.scroll.min(body.len().saturating_sub(room));
    let more = body.len().saturating_sub(start + room);
    for segs in body.into_iter().skip(start).take(room) {
        rows.push(row([vec![seg("  ")], segs].concat()).bg(t.code_bg));
    }
    if more > 0
        && let Some(last) = rows.last_mut()
    {
        *last = row(vec![ink(format!("  ↓ {more} more lines"), t.accent).bold()]).bg(t.code_bg);
    }
    filled(rows, height, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;
    use crate::theme::THEMES;
    use std::path::Path;

    #[test]
    fn long_entries_are_folded_and_open_in_the_detail() {
        let line = |id, entry, level, text: &str| LogLine { id, entry, level, text: text.into() };
        let mut lines = vec![line(1, 1, Level::Info, "start")];
        lines.push(line(2, 2, Level::Error, "Error: boom"));
        lines.extend((3..8).map(|i| line(i, 2, Level::Stack, "  at f")));
        let t = &THEMES[0];
        let links = Links { cwd: Path::new("/"), books: &[], color: t.blue };
        let info = LogsInfo { spec: "api".into(), live: true, tests: false, score: None, first: 1 };
        let mut view = LogsView { errors_only: true, ..LogsView::default() };
        let shown = plain(&rows(&info, &lines, &view, false, (100, 8), t, &links));
        assert_eq!(
            (shown.len(), shown[1].as_str(), shown[4].as_str()),
            (8, "▌ Error: boom", "▌   … +3 lines · click to see all")
        );
        view.detail = Some(Detail { line: 2, text: "at {\"a\":1}".into(), scroll: 0 });
        let shown = plain(&rows(&info, &lines, &view, false, (100, 6), t, &links));
        assert!(shown[0].contains("error  line 2 of 7"), "{shown:?}");
        assert_eq!(&shown[1..5], ["  at", "  {", "    \"a\": 1", "  }"]);
    }
}
