//! Today's requests of every AI, and the closed tickets of the project.
use super::{Look, rule, shown_tickets};
use crate::icons::I;
use crate::text::{Row, ink, left, one_line, right, row, seg};
use crate::theme::Theme;
use phx_base::format::{clock, compact};
use phx_domain::tickets::{Status, Ticket, short_when, stats};
use phx_usage::today::Today;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryTab {
    Requests,
    Tickets,
}

fn time(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map_or_else(|_| "--:--".into(), |d| clock(&d.with_timezone(&chrono::Local)))
}

fn took(ms: u64) -> String {
    match ms {
        0 => String::new(),
        ms if ms < 60_000 => format!("{:.0}s", ms as f64 / 1000.0),
        ms => format!("{}m{:02}s", ms / 60_000, ms % 60_000 / 1000),
    }
}

fn minutes(m: i64) -> String {
    if m < 60 { format!("{m}m") } else { format!("{}h{:02}", m / 60, m % 60) }
}

/// The lines that fit: the box, its tabs, headers and foot take the rest.
fn requests_room(day: &Today, height: usize) -> usize {
    height.saturating_sub(14 + day.summary.len()).max(3)
}

fn tickets_room(height: usize) -> usize {
    height.saturating_sub(15).max(3)
}

/// How far each one scrolls, and by how much a page moves.
pub fn requests_scroll(day: &Today, height: usize) -> (usize, usize) {
    let room = requests_room(day, height);
    (day.lines.len().saturating_sub(room), room - 1)
}

pub fn tickets_scroll(tickets: &[Ticket], height: usize) -> (usize, usize) {
    let room = tickets_room(height);
    (shown_tickets(tickets, true).len().saturating_sub(room), room - 1)
}

/// `scroll`: requests hidden below the last one shown, or tickets hidden above the first.
pub fn rows(day: &Today, tab: HistoryTab, scroll: usize, look: &Look) -> Vec<Row> {
    let t = look.t;
    let wide = look.cols.saturating_sub(4).min(100);
    let inner = wide - 4;
    let closed = shown_tickets(look.tickets, true);
    let head = |this: HistoryTab, name: &str, count: usize| {
        let on = this == tab;
        let label = ink(format!(" {name} "), if on { t.bg } else { t.text }).bg(on.then_some(t.accent)).bold_if(on);
        [label, ink(format!(" {count} "), if on { t.accent } else { t.dim })]
            .map(|s| s.action(format!("histtab:{name}")))
    };
    let mut tabs = head(HistoryTab::Requests, "requests", day.lines.len()).to_vec();
    tabs.push(seg("  "));
    tabs.extend(head(HistoryTab::Tickets, "tickets", closed.len()));
    tabs.push(ink("   tab switches", t.dim));
    let mut body = vec![row(tabs), rule(inner, t)];
    let title = match tab {
        HistoryTab::Requests => {
            body.extend(requests(day, scroll, inner, look));
            format!("today's history · {}", day.day.split('-').rev().collect::<Vec<_>>().join("/"))
        }
        HistoryTab::Tickets => {
            body.extend(tickets(closed, scroll, inner, look));
            format!("history · tickets of {}", phx_base::paths::base_name(look.state.tab.cwd.as_ref()))
        }
    };
    look.boxed(&title, body, wide)
}

fn more(n: usize, what: &str, t: &Theme) -> Row {
    row(vec![ink(if n > 0 { what.replace('#', &n.to_string()) } else { String::new() }, t.dim)])
}

fn requests(day: &Today, scroll: usize, inner: usize, look: &Look) -> Vec<Row> {
    let t = look.t;
    let (ai, tokens, lasted) = (22, 8, 9);
    let place = inner.saturating_sub(6 + ai + tokens + lasted).max(10);
    let line = |cells: [(String, ratatui::style::Color); 5]| {
        let [time, name, wher, count, took] = cells;
        row(vec![
            ink(left(&time.0, 6), time.1),
            ink(left(&name.0, ai - 1), name.1),
            ink(format!(" {}", left(&wher.0, place)), wher.1),
            ink(right(&count.0, tokens), count.1),
            ink(right(&took.0, lasted), took.1),
        ])
    };
    let names = ["time", "AI", "where", "tokens", "duration"];
    let mut rows = vec![line(names.map(|n| (n.into(), t.dim))), rule(inner, t)];
    let end = day.lines.len().saturating_sub(scroll);
    let start = end.saturating_sub(requests_room(day, look.height));
    rows.push(more(start, "↑ # older", t));
    if day.lines.is_empty() {
        rows.push(row(vec![ink("no requests today", t.dim)]));
    }
    for l in &day.lines[start..end] {
        let count = if l.tokens > 0 { compact(l.tokens) } else { String::new() };
        rows.push(line([
            (time(&l.at), t.white),
            (one_line(&l.ai), if l.ok { t.text } else { t.red }),
            (one_line(&l.place), t.dim),
            (count, t.white),
            (took(l.ms), t.dim),
        ]));
    }
    rows.extend([more(day.lines.len() - end, "↓ # newer", t), rule(inner, t)]);
    for r in &day.summary {
        let tokens = if r.tokens > 0 { format!(" · {} tokens", compact(r.tokens)) } else { String::new() };
        rows.push(row(vec![
            ink(left(&r.ai, 10), t.text),
            ink(format!("{}–{}", time(&r.first), time(&r.last)), t.white),
            ink(format!("  {} request{}{tokens}", r.requests, if r.requests == 1 { "" } else { "s" }), t.dim),
        ]));
    }
    let keys = "↑↓ pgup pgdn scroll · home first · end last · esc closes";
    rows.extend([row(vec![]), row(vec![ink(left(keys, inner), t.dim)])]);
    rows
}

fn tickets(mut list: Vec<&Ticket>, scroll: usize, inner: usize, look: &Look) -> Vec<Row> {
    let t = look.t;
    fn closed(x: &Ticket) -> &str {
        x.delivered.as_deref().unwrap_or(&x.updated)
    }
    list.sort_by(|a, b| closed(b).cmp(closed(a)));
    let (id, when, lasted) = (6, 13, 8);
    let title = inner.saturating_sub(2 + id + when + lasted).max(10);
    let head = format!("  {}{}{}{}", left("#", id), left("ticket", title), left("closed", when), right("took", lasted));
    let mut rows = vec![row(vec![ink(head, t.dim)]), rule(inner, t), more(scroll, "↑ # newer", t)];
    if list.is_empty() {
        rows.push(row(vec![ink("no finished tickets in this project yet", t.dim)]));
    }
    let room = tickets_room(look.height);
    for x in list.iter().skip(scroll).take(room) {
        let done = x.status == Status::Done;
        let segs = vec![
            ink(format!("{} ", if done { I.done } else { I.close }), if done { t.green } else { t.red }),
            ink(left(&format!("#{}", x.id), id), t.dim),
            ink(left(&one_line(&x.title), title - 1), if done { t.text } else { t.dim }),
            ink(format!(" {}", left(&short_when(closed(x)), when)), t.dim),
            ink(right(&x.minutes.map(minutes).unwrap_or_default(), lasted), t.white),
        ];
        rows.push(row(segs).action(format!("ticketopen:{}", x.id)));
    }
    rows.extend([more(list.len().saturating_sub(scroll + room), "↓ # older", t), rule(inner, t)]);
    let times = stats(list.iter().copied());
    let cancelled = list.iter().filter(|x| x.status == Status::Cancelled).count();
    let time = |m: Option<i64>| ink(m.map_or("–".into(), minutes), t.white);
    rows.push(row(vec![
        ink(format!("{} done", list.len() - cancelled), t.green),
        ink(" · ", t.dim),
        ink(format!("{cancelled} cancelled"), if cancelled > 0 { t.red } else { t.dim }),
        ink(" · median ", t.dim),
        time(times.median),
        ink(" · average ", t.dim),
        time(times.average),
    ]));
    rows.extend([row(vec![]), row(vec![ink(left("↑↓ pgup pgdn scroll · click opens · esc closes", inner), t.dim)])]);
    rows
}
