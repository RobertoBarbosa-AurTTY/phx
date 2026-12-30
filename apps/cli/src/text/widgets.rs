//! Bars, charts and tables inside an answer.
use super::{Row, Seg, ink, left, right, row, seg, spaces, spread, truncate, width, width_of};
use crate::theme::Theme;
use ratatui::style::Color;
use regex::Regex;
use std::sync::LazyLock;

/// A thin bar, exact to half a cell. What is empty is drawn in `track`.
pub fn bar(share: f64, cols: usize, color: Color, track: Color) -> Vec<Seg> {
    let halves = (share.clamp(0.0, 1.0) * cols as f64 * 2.0).round() as usize;
    let (full, half) = (halves / 2, halves % 2);
    let mut segs = vec![ink("━".repeat(full), color)];
    if half == 1 {
        segs.push(ink("╸", color));
    }
    segs.push(ink("━".repeat(cols - full - half), track));
    segs.retain(|s| !s.text.is_empty());
    segs
}

/// "Current session: 31% used · resets …", from Claude Code's `/usage`, as a bar.
pub fn usage(line: &str, cols: usize, t: &Theme) -> Option<Vec<Row>> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*(.+?):\s*(\d{1,3}(?:\.\d+)?)%\s+used\b\s*[·•-]?\s*(.*)$").expect("a constant pattern")
    });
    let m = LINE.captures(line)?;
    let share = m[2].parse::<f64>().ok()? / 100.0;
    let color = t.level(share);
    let head =
        spread(vec![ink(&m[1], t.white).bold()], vec![ink(format!("{}% used", &m[2]), color).bold()], cols, None);
    let mut rows = vec![row(head), row(bar(share, cols, color, t.line))];
    if !m[3].is_empty() {
        rows.push(row(vec![ink(&m[3], t.dim)]));
    }
    Some(rows)
}

/// "  63%  Start fresh when …", from the same report.
pub fn share(line: &str, cols: usize, t: &Theme) -> Option<Row> {
    static LINE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\s+)(\d{1,3}(?:\.\d+)?)%\s{2,}(.+)$").expect("a constant pattern"));
    let m = LINE.captures(line)?;
    let mut segs = vec![seg(&m[1])];
    segs.extend(bar(m[2].parse::<f64>().ok()? / 100.0, 10, t.accent, t.line));
    segs.push(ink(format!(" {}%  ", right(&m[2], 3)), t.accent));
    segs.push(ink(&m[3], t.text));
    Some(row(truncate(segs, cols)))
}

struct Item {
    label: String,
    value: f64,
    max: Option<f64>,
    shown: String,
}

/// "Label: 45%", "Label: 3/10", "Label: 12 ms"; one may be "title: …".
fn items(lines: &[&str]) -> (Option<String>, Vec<Item>) {
    static TITLE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^title\s*:\s*(.+)$").expect("a constant pattern"));
    static ITEM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(.+?)\s*[:=|]\s*(-?[\d.,]+)\s*(%|/\s*([\d.,]+))?\s*(\S.*)?$").expect("a constant pattern")
    });
    let number = |s: &str| s.replace(',', ".").parse::<f64>().ok();
    let (mut title, mut items) = (None, vec![]);
    for line in lines.iter().map(|l| l.trim()) {
        if let Some(m) = TITLE.captures(line) {
            title = Some(m[1].to_string());
            continue;
        }
        let Some(m) = ITEM.captures(line) else { continue };
        let Some(value) = number(&m[2]) else { continue };
        let percent = m.get(3).is_some_and(|x| x.as_str() == "%");
        let (max, unit) = match (percent, m.get(4), m.get(5)) {
            (true, ..) => (Some(100.0), "%".into()),
            (_, Some(of), _) => (number(of.as_str()), format!("/{}", of.as_str())),
            (_, _, Some(unit)) => (None, format!(" {}", unit.as_str())),
            _ => (None, String::new()),
        };
        let label = m[1].trim_start_matches(['-', '*', '•']).trim_start().to_string();
        items.push(Item { label, value, max, shown: format!("{}{unit}", &m[2]) });
    }
    (title, items)
}

fn columns(items: &[Item], cols: usize, label_max: usize) -> (usize, usize, usize) {
    let label = items.iter().map(|i| width(&i.label)).max().unwrap_or(0).clamp(4, label_max);
    let value = items.iter().map(|i| width(&i.shown)).max().unwrap_or(0).max(3);
    (label, value, cols.saturating_sub(label + value + 4).max(6))
}

fn titled(title: Option<String>, t: &Theme) -> Vec<Row> {
    title.map(|title| row(vec![ink(title, t.white).bold()])).into_iter().collect()
}

/// A ```progress block.
pub fn progress(lines: &[&str], cols: usize, t: &Theme) -> Vec<Row> {
    let (title, items) = items(lines);
    let (label_w, value_w, bar_w) = columns(&items, cols, 28);
    let mut rows = titled(title, t);
    for i in &items {
        let share = i.value / i.max.filter(|m| *m != 0.0).unwrap_or(100.0);
        let color = if share >= 1.0 { t.green } else { t.accent };
        let mut segs = vec![ink(left(&i.label, label_w), t.text), seg("  ")];
        segs.extend(bar(share, bar_w, color, t.line));
        segs.extend([seg("  "), ink(right(&i.shown, value_w), color).bold()]);
        rows.push(row(segs));
    }
    rows
}

/// A ```chart block: horizontal bars.
pub fn chart(lines: &[&str], cols: usize, t: &Theme) -> Vec<Row> {
    let (title, items) = items(lines);
    let (label_w, _, bar_w) = columns(&items, cols, 24);
    let max = items.iter().map(|i| i.value.abs()).fold(1e-9, f64::max);
    let palette = [t.accent, t.blue, t.green, t.purple, t.yellow, t.red];
    let mut rows = titled(title, t);
    for (i, item) in items.iter().enumerate() {
        let color = palette[i % palette.len()];
        // Lower halves: thick bars that still leave a gap between rows.
        let halves = ((item.value.abs() / max * bar_w as f64 * 2.0).round() as usize).max(1);
        let drawn = "▄".repeat(halves / 2) + if halves % 2 == 1 { "▖" } else { "" };
        rows.push(row(vec![
            ink(left(&item.label, label_w), t.text),
            ink(" │", t.line),
            ink(drawn, color),
            ink(format!(" {}", item.shown), color).bold(),
        ]));
    }
    rows
}

/// A table with borders; its columns shrink to fit. `cell` draws the text of one, and is told when it is of the header.
pub fn table(lines: &[&str], cols: usize, t: &Theme, cell: impl Fn(&str, bool) -> Vec<Seg>) -> Vec<Row> {
    static RULE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$").expect("a constant pattern"));
    static NUMBER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[-+]?[\d.,]+\s*%?$|^$").expect("a constant pattern"));
    let cells = |line: &&&str| -> Vec<String> {
        let line = line.trim();
        let line = line.strip_prefix('|').unwrap_or(line);
        line.strip_suffix('|').unwrap_or(line).split('|').map(|c| c.trim().to_string()).collect()
    };
    let data: Vec<Vec<String>> = lines.iter().filter(|l| !RULE.is_match(l)).map(|l| cells(&l)).collect();
    let n = data.iter().map(Vec::len).max().unwrap_or(0);
    if n == 0 {
        return vec![];
    }
    let text = |r: &'_ [String], c: usize| r.get(c).cloned().unwrap_or_default();
    let drawn: Vec<Vec<Vec<Seg>>> =
        data.iter().enumerate().map(|(i, r)| (0..n).map(|c| cell(&text(r, c), i == 0)).collect()).collect();
    let mut widths: Vec<usize> =
        (0..n).map(|c| drawn.iter().map(|r| width_of(&r[c])).max().unwrap_or(1).max(1)).collect();
    let numeric: Vec<bool> = (0..n).map(|c| data[1..].iter().all(|r| NUMBER.is_match(&text(r, c)))).collect();
    let budget = cols.saturating_sub(3 * n + 1);
    while widths.iter().sum::<usize>() > budget {
        let Some(widest) = widths.iter_mut().rev().max().filter(|w| **w > 3) else { break };
        *widest -= 1;
    }
    let line = |l: &str, m: &str, r: &str| {
        let middle: Vec<String> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
        row(vec![ink(format!("{l}{}{r}", middle.join(m)), t.line)])
    };
    let one = |cells: &[Vec<Seg>], header: bool| {
        let mut segs = vec![ink("│", t.line)];
        for (i, c) in cells.iter().enumerate() {
            let c = truncate(c.clone(), widths[i]);
            let pad = spaces(widths[i].saturating_sub(width_of(&c)));
            segs.push(seg(" "));
            if numeric[i] && !header {
                segs.push(pad);
                segs.extend(c);
            } else {
                segs.extend(c);
                segs.push(pad);
            }
            segs.extend([seg(" "), ink("│", t.line)]);
        }
        row(segs)
    };
    let mut rows = vec![line("╭", "┬", "╮"), one(&drawn[0], true)];
    if drawn.len() > 1 {
        rows.push(line("├", "┼", "┤"));
    }
    rows.extend(drawn[1..].iter().map(|r| one(r, false)));
    rows.push(line("╰", "┴", "╯"));
    rows
}

#[cfg(test)]
mod tests {
    use super::super::plain;
    use super::*;
    use crate::theme::THEMES;

    #[test]
    fn draws_the_values() {
        let t = &THEMES[0];
        assert_eq!(
            plain(&progress(&["title: Fases", "- Um: 100%", "Dois: 1/2"], 24, t)),
            ["Fases", "Um    ━━━━━━━━━━━━  100%", "Dois  ━━━━━━━━━━━━   1/2"]
        );
        assert_eq!(plain(&chart(&["a: 10", "b: 5 ms"], 20, t)), ["a    │▄▄▄▄▄▄▄▄ 10", "b    │▄▄▄▄ 5 ms"]);
        assert_eq!(
            plain(&usage("Current session: 31% used · resets 4pm", 30, t).unwrap())[0],
            "Current session       31% used"
        );
        assert!(share("  63%  Start fresh", 40, t).is_some() && usage("50% of it", 30, t).is_none());
    }

    #[test]
    fn a_table_fits_and_aligns_numbers() {
        let rows = table(&["| Nome | Qtd |", "|---|---:|", "| martelo de borracha | 2 |"], 20, &THEMES[0], |s, _| {
            vec![seg(s)]
        });
        assert_eq!(
            plain(&rows),
            [
                "╭────────────┬─────╮",
                "│ Nome       │ Qtd │",
                "├────────────┼─────┤",
                "│ martelo d… │   2 │",
                "╰────────────┴─────╯"
            ]
        );
    }
}
