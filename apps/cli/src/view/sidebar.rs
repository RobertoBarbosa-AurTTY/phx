//! The column at the left: the conversations of the folder, its tasks, the context and the tickets.
use crate::icons::I;
use crate::text::{Row, Seg, blank, fit, ink, left, one_line, row, seg, width, width_of};
use crate::theme::Theme;
use phx_domain::state::TaskStatus;
use phx_domain::tickets::Ticket;
use phx_engine::wire::TabInfo;

pub struct Conversation {
    pub id: String,
    pub title: String,
    /// When it last changed.
    pub at: i64,
}

pub struct Sidebar<'a> {
    pub focused: bool,
    /// The open ones; none when tickets are off.
    pub tickets: Option<Vec<&'a Ticket>>,
    pub conversations: &'a [Conversation],
    /// The one asking "delete?".
    pub confirm: Option<&'a str>,
    /// The conversation has messages.
    pub started: bool,
    pub now: i64,
}

/// "now", "5m", "3h", "2d", "4w".
fn ago(ms: i64, now: i64) -> String {
    match (now - ms) / 60_000 {
        i64::MIN..1 => "now".into(),
        m @ 1..60 => format!("{m}m"),
        m @ 60..1440 => format!("{}h", m / 60),
        m @ 1440..10080 => format!("{}d", m / 1440),
        m => format!("{}w", m / 10080),
    }
}

struct Card<'a> {
    cols: usize,
    t: &'a Theme,
}

impl Card<'_> {
    /// Columns for the text: a margin, the borders and a space at each side are taken.
    fn inner(&self) -> usize {
        self.cols - 5
    }

    fn line(&self, segs: Vec<Seg>) -> Row {
        let edge = self.t.line;
        row([vec![seg(" "), ink("│ ", edge)], fit(segs, self.inner(), None), vec![ink(" │", edge)]].concat())
    }

    fn quiet(&self, text: impl std::fmt::Display) -> Row {
        self.line(vec![ink(format!("  {text}"), self.t.dim)])
    }

    /// The title and the counter are in the border.
    fn top(&self, title: &str, counter: Option<Seg>) -> Row {
        let edge = self.t.line;
        let head = vec![seg(" "), ink("╭─ ", edge), ink(title, self.t.text).bold(), seg(" ")];
        let tail = match counter {
            Some(counter) => vec![seg(" "), counter, ink(" ─╮", edge)],
            None => vec![ink("╮", edge)],
        };
        let fill = self.cols.saturating_sub(width_of(&head) + width_of(&tail)).max(1);
        row([head, vec![ink("─".repeat(fill), edge)], tail].concat())
    }

    fn bottom(&self) -> Row {
        row(vec![ink(format!(" ╰{}╯", "─".repeat(self.cols - 3)), self.t.line)])
    }

    fn whole(&self, title: &str, counter: Option<Seg>, lines: Vec<Row>) -> Vec<Row> {
        [vec![self.top(title, counter)], lines, vec![self.bottom()]].concat()
    }

    fn meter(&self, label: &str, share: f64, color: ratatui::style::Color) -> Row {
        let share = share.clamp(0.0, 1.0);
        let bar = self.inner().saturating_sub(width(label) + 5).max(4);
        let full = (share * bar as f64).round() as usize;
        self.line(vec![
            ink(label, self.t.dim),
            ink("━".repeat(full), color),
            ink("━".repeat(bar - full), self.t.line),
            ink(format!(" {:>4}", format!("{:.0}%", share * 100.0)), self.t.dim),
        ])
    }
}

pub fn sidebar(tab: &TabInfo, v: &Sidebar, cols: usize, height: usize, t: &Theme) -> Vec<Row> {
    let card = Card { cols, t };
    // From the bottom up: the history takes the height that is left.
    let mut lower = vec![];
    if let Some(open) = &v.tickets {
        let mut lines = vec![];
        if open.is_empty() {
            lines.push(card.quiet(format!("{} no open requests", I.todo)).action("tickets"));
        }
        for x in open.iter().take(4) {
            let segs = vec![
                ink(format!("{} ", I.ticket), t.yellow),
                ink(format!("#{} ", x.id), t.dim),
                ink(one_line(&x.title), t.text),
            ];
            lines.push(card.line(segs).action(format!("ticketopen:{}", x.id)));
        }
        if open.len() > 4 {
            lines.push(card.quiet(format!("⋯  {} more", open.len() - 4)).action("tickets"));
        }
        let counter =
            if open.is_empty() { ink("view", t.accent) } else { ink(format!("{} open", open.len()), t.yellow) };
        let mut rows = card.whole("TICKETS", Some(counter), lines);
        rows[0].action = Some("tickets".into());
        lower.extend(rows);
    }

    let label = |i: usize, name: &str| ink(left(if i == 0 { name } else { "" }, 8), t.dim);
    let mut context = vec![];
    if tab.context_window > 0 {
        let share = tab.context_used as f64 / tab.context_window as f64;
        let color = if share > 0.8 {
            t.red
        } else if share > 0.5 {
            t.yellow
        } else {
            t.accent
        };
        context.push(card.meter("tokens  ", share, color));
    }
    if tab.files.is_empty() {
        context.push(card.line(vec![label(0, "files"), ink("none yet", t.dim)]));
    }
    for (i, f) in tab.files[tab.files.len().saturating_sub(6)..].iter().enumerate() {
        context.push(card.line(vec![label(i, "files"), ink(format!("{} ", I.file), t.blue), ink(one_line(f), t.text)]));
    }
    if tab.mcp.is_empty() {
        let text = if tab.session_id.is_some() { "no servers" } else { "◌ 1st message" };
        context.push(card.line(vec![label(0, "mcp"), ink(text, t.dim)]));
    }
    for (i, s) in tab.mcp.iter().take(5).enumerate() {
        let (icon, text) = match s.status.as_str() {
            "connected" => (t.green, t.text),
            "failed" => (t.red, t.dim),
            _ => (t.dim, t.dim),
        };
        context.push(card.line(vec![label(i, "mcp"), ink(format!("{} ", I.plug), icon), ink(one_line(&s.name), text)]));
    }
    lower.extend(card.whole("CONTEXT", None, context));

    let (done, all) = (tab.tasks.iter().filter(|x| x.status == TaskStatus::Completed).count(), tab.tasks.len());
    let mut tasks = vec![];
    if all == 0 {
        tasks.push(card.quiet(format!("{} no tasks", I.todo)));
    } else {
        tasks.push(card.meter("", done as f64 / all as f64, t.green));
    }
    for task in tab.tasks.iter().take(6) {
        let (icon, color, text) = match task.status {
            TaskStatus::Completed => (I.done, t.green, t.dim),
            TaskStatus::InProgress => (I.progress, t.yellow, t.white),
            TaskStatus::Pending => (I.todo, t.dim, t.text),
        };
        tasks.push(card.line(vec![ink(format!("{icon} "), color), ink(one_line(&task.content), text)]));
    }
    if all > 6 {
        tasks.push(card.quiet(format!("⋯  {} more", all - 6)));
    }
    lower.extend(card.whole("TASKS", (all > 0).then(|| ink(format!("{done}/{all}"), t.dim)), tasks));
    if v.focused {
        lower.push(row(vec![ink(if v.confirm.is_some() { "  y delete  n keep" } else { "  ⏎ new  esc back" }, t.dim)]));
    }

    // A new conversation: a box of its own.
    let current = tab.session_id.is_none();
    let lit = v.focused || current;
    let edge = if v.focused { t.accent } else { t.line };
    let inner = cols - 3;
    let wanted = if current && v.started { "now" } else { "ctrl+n" };
    let hint = if inner >= 22 + wanted.len() { format!("{wanted} ") } else { String::new() };
    let button = vec![
        ink(if lit { "▌" } else { " " }, t.accent),
        ink(format!(" {}  ", I.plus), if lit { t.accent } else { t.green }),
        ink("new conversation", if lit { t.white } else { t.text }).bold_if(lit),
    ];
    let button = fit(button, inner - hint.len(), None);
    let new = [
        vec![ink(format!(" ╭{}╮", "─".repeat(inner)), edge)],
        [vec![ink(" │", edge)], button, vec![ink(hint, t.dim), ink("│", edge)]].concat(),
        vec![ink(format!(" ╰{}╯", "─".repeat(inner)), edge)],
    ];
    let mut rows = vec![blank()];
    rows.extend(new.map(|segs| row(segs).action("conv:0")));

    let all = v.conversations;
    let room = height.saturating_sub(rows.len() + lower.len() + 2).max(1);
    let shown = if all.len() > room { room - 1 } else { all.len() };
    rows.push(card.top("HISTORY", (!all.is_empty()).then(|| ink(all.len().to_string(), t.dim))));
    for c in &all[..shown] {
        if v.confirm == Some(c.id.as_str()) {
            let (yes, no) = (format!("convdel-yes:{}", c.id), "convdel-no");
            let segs = vec![
                ink(format!("{} delete? ", I.trash), t.red).bold(),
                ink("y", t.red).bold().action(yes.as_str()),
                ink(" yes", t.text).action(yes.as_str()),
                seg("  "),
                ink("n", t.white).bold().action(no),
                ink(" no", t.text).action(no),
            ];
            rows.push(card.line(segs).action(no));
            continue;
        }
        let open = tab.session_id.as_deref() == Some(c.id.as_str());
        let tail = vec![
            ink(format!(" {:>3} ", ago(c.at, v.now)), t.dim),
            ink(I.trash, t.dim).action(format!("convdel:{}", c.id)),
        ];
        let title = ink(one_line(&c.title), if open { t.white } else { t.text }).bold_if(open);
        let title = fit(vec![title], card.inner().saturating_sub(1 + width_of(&tail)), None);
        let segs = [vec![ink(if open { "▌" } else { " " }, t.accent)], title, tail].concat();
        rows.push(card.line(segs).action(format!("conv:{}", c.id)));
    }
    if all.is_empty() {
        rows.push(card.quiet(format!("{} no conversations yet", I.chat)));
    } else if shown < all.len() {
        rows.push(card.quiet(format!("⋯  {} more", all.len() - shown)));
    }
    while rows.len() + 1 + lower.len() < height {
        rows.push(card.line(vec![]));
    }
    rows.push(card.bottom());
    rows.extend(lower);
    rows.truncate(height);
    rows
}
