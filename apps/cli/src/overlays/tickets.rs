//! The tickets of the project: the open ones or the closed, how long they take, and the marked one.
use super::{Look, button, mark, rule, shown_tickets};
use crate::icons::I;
use crate::text::{Row, blank, ink, left, one_line, row, seg};
use crate::theme::Theme;
use crate::view::chrome::{paragraph, window};
use phx_base::paths;
use phx_domain::tickets::{Status, Ticket, duration, parse_when, short_when, stats};
use ratatui::style::Color;

fn color(status: Status, t: &Theme) -> Color {
    match status {
        Status::Open => t.yellow,
        Status::Done => t.green,
        Status::Cancelled => t.dim,
    }
}

fn detail(x: &Ticket, inner: usize, look: &Look) -> Vec<Row> {
    let t = look.t;
    let mut rows = vec![];
    if !x.scope.is_empty() {
        rows.extend(paragraph(&format!("Scope: {}", x.scope), inner, t.text));
    }
    if !x.result.is_empty() {
        let what = if x.status == Status::Cancelled { "Reason" } else { "Solution" };
        rows.extend(paragraph(&format!("{what}: {}", x.result), inner, color(x.status, t)));
    }
    let opened = short_when(&x.created);
    let when = match (x.status, &x.delivered, parse_when(&x.created)) {
        (Status::Done, Some(at), _) => {
            let took = x.minutes.map(|m| format!(" ({})", duration(m))).unwrap_or_default();
            format!("opened {opened} · delivered {}{took}", short_when(at))
        }
        (Status::Open, _, Some(at)) => {
            format!("opened {opened} · {} ago", duration(((look.now - at.timestamp_millis()) / 60_000).max(0)))
        }
        _ => format!("opened {opened} · {} {}", x.status.name(), short_when(&x.updated)),
    };
    rows.extend(paragraph(&format!("{when} · {}", paths::base_name(&x.path)), inner, t.dim));
    let to = |icon: &str, what: &str, color, action: &str| button(format!(" {icon} {what} "), color, action.into(), t);
    rows.extend([
        blank(),
        row(vec![
            to(I.done, "done", t.green, "ticketset:done"),
            seg(" "),
            to(I.close, "cancel", t.red, "ticketset:cancelled"),
            seg(" "),
            to(I.todo, "reopen", t.yellow, "ticketset:open"),
            seg(" "),
            to(I.edit, "note", t.blue, "ticketedit"),
        ]),
    ]);
    rows
}

pub fn rows(closed: bool, look: &Look) -> Vec<Row> {
    let (t, (wide, inner), index) = (look.t, look.small(), look.index);
    let list = shown_tickets(look.tickets, closed);
    let count = |status| look.tickets.iter().filter(|x| x.status == status).count();
    let detail = list.get(index).map(|x| detail(x, inner, look)).unwrap_or_default();
    let filter = |name: &str, on: bool, action: &str| {
        ink(format!(" {} {name} ", if on { "●" } else { " " }), if on { t.white } else { t.dim })
            .bold_if(on)
            .action(action)
    };
    let mut body = vec![row(vec![
        filter("open", !closed, "ticketfilter:0"),
        filter("history", closed, "ticketfilter:1"),
        ink(format!("   {}", paths::base_name(look.state.tab.cwd.as_ref())), t.dim),
    ])];
    let took = stats(look.tickets);
    body.push(row(match (took.average, took.median) {
        (Some(average), Some(median)) => vec![
            ink(format!("{} average ", I.gauge), t.dim),
            ink(duration(average), t.green).bold(),
            ink("  ·  median ", t.dim),
            ink(duration(median), t.green).bold(),
            ink(
                format!(
                    "  ·  {} done  ·  {} cancelled  ·  {} open",
                    count(Status::Done),
                    count(Status::Cancelled),
                    count(Status::Open)
                ),
                t.dim,
            ),
        ],
        _ => vec![ink(format!("{} delivery time: no ticket done yet", I.gauge), t.dim)],
    }));
    body.push(rule(inner, t));
    let max = look.height.saturating_sub(8 + detail.len()).max(3);
    for i in window(index, list.len(), max) {
        let (x, on) = (list[i], i == index);
        let segs = vec![
            mark(on, t),
            ink(left(&format!("#{}", x.id), 6), t.dim),
            ink(left(x.status.name(), 11), color(x.status, t)),
            ink(left(&x.minutes.map(duration).unwrap_or_default(), 12), t.dim),
            ink(one_line(&x.title), if on { t.white } else { t.text }),
        ];
        body.push(row(segs).bg(on.then_some(t.selected)).action(format!("ticketpick:{i}")));
    }
    if list.is_empty() {
        let text = if closed {
            "No done or cancelled tickets in this project yet."
        } else {
            "No open tickets. Claude opens a ticket when you ask for a piece of work."
        };
        body.extend(paragraph(text, inner, t.dim));
    }
    body.push(blank());
    body.extend(detail);
    body.push(row(vec![ink("d done · c cancel · r reopen · ⏎ note · n new · tab open/history", t.dim)]));
    look.boxed(&format!("{} tickets", I.ticket), body, wide)
}
