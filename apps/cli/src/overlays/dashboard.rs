//! Today's use of each model and what handing work out saved.
use super::{Look, rule};
use crate::text::{Row, Seg, blank, ink, left, right, row, seg, spaces, width};
use crate::theme::Theme;
use crate::view::chrome::paragraph;
use phx_base::format::{compact, money};
use phx_usage::dashboard::{Dashboard, Line};
use phx_usage::delegations::Summary;
use ratatui::style::Color;

fn section(title: &str, note: &str, t: &Theme) -> Row {
    row(vec![ink("▍", t.accent), ink(title, t.white).bold(), ink(format!("  {note}"), t.dim)])
}

fn bar(share: f64, cols: usize, color: Color, t: &Theme) -> [Seg; 2] {
    let full = ((share.clamp(0.0, 1.0) * cols as f64).round() as usize).min(cols);
    [ink("━".repeat(full), color), ink("━".repeat(cols - full), t.line)]
}

fn backends(d: &Dashboard, inner: usize, t: &Theme) -> Vec<Row> {
    let total: u64 = d.lines.iter().map(|l| l.tokens).sum();
    // What the box has left goes half to the bar and half to the numbers.
    let (label, mut calls, mut tokens, mut share, mut paid, mut api) = (17, 9, 8, 14, 8, 10);
    let extra = inner.saturating_sub(2 + label + calls + tokens + share + paid + api);
    let each = extra / 8;
    for n in [&mut calls, &mut tokens, &mut paid, &mut api] {
        *n += each;
    }
    share += extra - each * 4;
    let head = [
        right("requests", calls),
        right("tokens", tokens),
        right("share", share),
        right("paid", paid),
        right("as API", api),
    ];
    let mut rows = vec![row(vec![ink(format!("  {}{}", left("backend", label), head.concat()), t.dim)])];
    let one = |l: &Line| {
        // One without use today stays, but quiet.
        let used = l.calls > 0 || l.tokens > 0;
        let part = if total > 0 { l.tokens as f64 / total as f64 } else { 0.0 };
        let tone = if used { t.text } else { t.dim };
        let mut segs = vec![
            ink(if used { "● " } else { "○ " }, if used { t.green } else { t.line }),
            ink(left(l.label, label), if used { t.white } else { t.dim }).bold_if(used),
            ink(right(&l.calls.to_string(), calls), tone),
            ink(right(&compact(l.tokens), tokens), tone),
            seg("  "),
        ];
        segs.extend(if used { bar(part, share - 7, t.accent, t) } else { [spaces(share - 7), seg("")] });
        let percent = if used { format!("{:.0}%", part * 100.0) } else { "–".into() };
        segs.push(ink(right(&percent, 5), t.dim));
        let color = if l.paid.is_some_and(|p| p > 0.0) { t.yellow } else { t.dim };
        segs.push(ink(right(&l.paid.map_or("plan".into(), money), paid), color));
        segs.push(ink(right(&money(l.claude_equiv), api), tone));
        row(segs)
    };
    for l in &d.lines {
        rows.push(one(l));
        let Some(quota) = &l.quota else { continue };
        let k = quota.used as f64 / quota.limit.max(1) as f64;
        let color = if k >= 0.8 {
            t.red
        } else if k >= 0.6 {
            t.yellow
        } else {
            t.green
        };
        let (lead, count) = ("    quota ", format!(" {}/{}", quota.used, quota.limit));
        // It ends where the column of the share ends.
        let cols = (2 + label + calls + tokens + share).saturating_sub(width(lead) + width(&count)).max(6);
        let mut segs = vec![ink(lead, t.dim)];
        segs.extend(bar(k, cols, color, t));
        segs.push(ink(count, if quota.used > 0 { t.text } else { t.dim }));
        segs.push(ink(right(&format!("resets {}", d.free_reset), paid + api), t.dim));
        rows.push(row(segs));
    }
    rows
}

fn delegations(today: &Summary, month: &Summary, t: &Theme) -> Vec<Row> {
    // Nothing in 30 days: one line, not an empty table.
    if today.total + month.total == 0 {
        return vec![row(vec![ink("  no delegations in the last 30 days", t.dim)])];
    }
    let cols = [8, 10, 11, 10, 10, 9, 12];
    let head = ["patches", "applied", "discarded", "hit rate", "tests ok", "cost", "per apply"];
    let line = |label: &str, tone: Color, cells: [(String, Color); 7]| {
        let mut segs = vec![ink(left(label, 12), tone)];
        segs.extend(cells.into_iter().zip(cols).map(|((text, color), w)| ink(right(&text, w), color)));
        row(segs)
    };
    let mut rows = vec![line("", t.dim, head.map(|h| (h.into(), t.dim)))];
    for (label, s) in [("  today", today), ("  30 days", month)] {
        if s.total == 0 {
            rows.push(row(vec![ink(left(label, 12), t.dim), ink("no delegations", t.dim)]));
            continue;
        }
        let some = |n: u64, color| if n > 0 { color } else { t.white };
        let hit = s.hit_rate.map_or(t.dim, |h| {
            if h >= 0.7 {
                t.green
            } else if h >= 0.4 {
                t.yellow
            } else {
                t.red
            }
        });
        rows.push(line(
            label,
            t.text,
            [
                (s.patches.to_string(), t.white),
                (s.applied.to_string(), some(s.applied, t.green)),
                (s.discarded.to_string(), some(s.discarded, t.red)),
                (s.hit_rate.map_or("–".into(), |h| format!("{:.0}%", h * 100.0)), hit),
                (
                    format!("{}/{}", s.test_passed, s.patches),
                    if s.test_passed == s.patches { t.green } else { t.yellow },
                ),
                (money(s.cost), t.yellow),
                (s.cost_per_applied.map_or("–".into(), money), t.dim),
            ],
        ));
        let warnings = [
            (s.pending, "waiting"),
            (s.applied - s.applied_with_proof, "applied without proof"),
            (s.empty, "with no change"),
            (s.failed, "didn't finish"),
        ];
        let warnings: Vec<String> =
            warnings.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect();
        if !warnings.is_empty() {
            rows.push(row(vec![ink(format!("{}⚠ {}", " ".repeat(12), warnings.join(" · ")), t.yellow)]));
        }
    }
    for n in &month.by_level {
        let level = serde_json::to_value(n.level).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        let cells = [
            n.patches.to_string(),
            n.applied.to_string(),
            String::new(),
            String::new(),
            String::new(),
            money(n.cost),
            String::new(),
        ];
        rows.push(line(&format!("  {level} 30d"), t.dim, cells.map(|c| (c, t.dim))));
    }
    rows
}

pub fn rows(d: &Dashboard, look: &Look) -> Vec<Row> {
    let (t, (wide, inner)) = (look.t, look.large());
    let api: f64 = d.lines.iter().map(|l| l.claude_equiv).sum();
    let some = |v: f64, color| if v > 0.0 { color } else { t.white };
    let tiles = [
        ("PAID TODAY", money(d.paid_usd), some(d.paid_usd, t.yellow), "real spend"),
        ("SAVED", money(d.saved_usd), some(d.saved_usd, t.green), "DeepSeek + free at Opus"),
        ("IF IT WERE API", money(api), t.text, "same tokens on Claude"),
    ];
    let cols = (inner - 2) / tiles.len();
    let line = |pick: &dyn Fn(usize) -> Seg| {
        let one = |i| {
            let s = pick(i);
            s.with(left(&s.text, cols))
        };
        row(std::iter::once(seg("  ")).chain((0..tiles.len()).map(one)).collect())
    };
    let mut body = vec![
        blank(),
        line(&|i| ink(tiles[i].0, t.dim)),
        line(&|i| ink(&tiles[i].1, tiles[i].2).bold()),
        line(&|i| ink(tiles[i].3, t.dim)),
        blank(),
        rule(inner, t),
        section("BACKENDS", "", t),
    ];
    body.extend(backends(d, inner, t));
    body.extend([blank(), rule(inner, t), section("CODE DELEGATION", "DeepSeek patches", t)]);
    body.extend(delegations(&d.delegations.today, &d.delegations.last30_days, t));
    body.extend([blank(), rule(inner, t)]);
    let note = "\"as API\": the same tokens priced on Claude (Opus; Sonnet/Haiku when that was the model). This computer only.";
    body.extend(paragraph(note, inner, t.dim));
    body.push(row(vec![ink(right("any key closes", inner), t.dim)]));
    let day = chrono::NaiveDate::parse_from_str(&d.day, "%Y-%m-%d")
        .map_or(d.day.clone(), |x| x.format("%a %d/%m").to_string());
    look.boxed(&format!("usage today · {day}"), body, wide)
}
