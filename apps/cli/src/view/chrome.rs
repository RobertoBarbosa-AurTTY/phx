//! What is around the chat: the tabs, the bar at the bottom, the message box, and the boxes that open over the chat.
use super::chat::short_model;
use crate::editor::Editor;
use crate::icons::I;
use crate::text::{
    Row, Seg, fit, graphemes, ink, one_line, paint, row, seg, spaces, spread, width, width_of, wrap, wrap_rows,
};
use crate::theme::Theme;
use phx_base::format::{self, compact, usd};
use phx_domain::model;
use phx_domain::session::PlanLimits;
use phx_domain::state::Mode;
use phx_engine::wire::{AppInfo, DeepseekInfo, TabInfo};
use ratatui::style::Color;

pub fn header(app: &AppInfo, cols: usize, t: &Theme, spinner: &str) -> Vec<Row> {
    let mut segs = vec![ink(" ✻ Phoenix A", t.accent).bold(), ink("  │  ", t.line)];
    for (i, tab) in app.tabs.iter().enumerate() {
        let active = i == app.active;
        let mark = match () {
            _ if active => String::new(),
            _ if tab.asking => format!(" {}", I.alert),
            _ if tab.busy => format!(" {spinner}"),
            _ if tab.unread => " ●".into(),
            _ => String::new(),
        };
        let name = ink(format!("[{}] {}{mark}", i + 1, one_line(&tab.name)), if active { t.white } else { t.dim });
        segs.push(name.bold_if(active).action(format!("tab:{i}")));
        if app.tabs.len() > 1 {
            segs.push(seg(" "));
            segs.push(ink(I.close, if active { t.red } else { t.dim }).action(format!("tabclose:{i}")));
        }
        segs.push(seg("   "));
    }
    segs.push(ink(format!(" {} ", I.plus), t.green).action("newtab"));
    let help = vec![ink(format!("{} ", I.help), t.blue).action("help"), ink("F1 help", t.dim).action("help"), seg(" ")];
    vec![row(spread(segs, help, cols, t.bg)).bg(t.bg), row(vec![ink("─".repeat(cols), t.line)]).bg(t.bg)]
}

/// "42m", "4h", "thu": when a window of the plan starts again (epoch seconds).
fn resets_in(at: i64, now: i64) -> String {
    let minutes = ((at * 1000 - now) as f64 / 60_000.0).round().max(0.0) as i64;
    match minutes {
        0..60 => format!("{minutes}m"),
        60..1440 => format!("{:.0}h", minutes as f64 / 60.0),
        _ => format::local(at * 1000).format("%a").to_string().to_lowercase(),
    }
}

fn effort(level: &str, t: &Theme) -> (&'static str, Color) {
    match level {
        "low" => ("◔", t.green),
        "high" => ("◕", t.yellow),
        "xhigh" | "max" => ("●", t.yellow),
        _ => ("◑", t.text),
    }
}

/// How much of the bar there is room for.
#[derive(Clone, Copy)]
struct Level {
    resets: bool,
    tokens: bool,
    branch: bool,
    session: bool,
    hint: &'static str,
    cells: usize,
    /// Without a new version the icon says nothing: it goes before the hint does.
    idle_update: bool,
}

/// Mode and agent · model and effort · context · tokens · plan … branch · update · ^k. A narrow terminal loses whole groups
/// instead of having one cut in half.
pub fn status(app: &AppInfo, tab: &TabInfo, cols: usize, t: &Theme, spinner: &str, now: i64) -> Row {
    let bg = t.status_bg;
    let agent_mode = tab.mode == Mode::Agent;
    let mode_color = if agent_mode { t.accent } else { t.blue };
    let custom = !app.agent.id.is_empty();
    let agent_color = if custom { t.purple } else { t.line };
    let mode = if agent_mode { "AGENT" } else { "CHAT" };
    let mode = match (tab.busy, tab.since) {
        (false, _) => format!(" {mode} "),
        (true, None) => format!(" {spinner} {mode} "),
        (true, Some(since)) => format!(" {spinner} {mode} {} ", format::elapsed(now - since)),
    };
    let agent = if custom { one_line(&app.agent.name) } else { "default".into() };
    let pill = vec![
        ink(I.cap_l, mode_color).action("mode"),
        ink(mode, t.bg).bg(mode_color).bold().action("mode"),
        ink(I.cap_r, mode_color).bg(agent_color).action("agents"),
        ink(format!(" {} {agent} ▾ ", I.agent), if custom { t.bg } else { t.text })
            .bg(agent_color)
            .bold()
            .action("agents"),
        ink(I.cap_r, agent_color).action("agents"),
    ];

    // DeepClaude is plain Claude until the economy starts; the name says which one is running.
    let name = short_model(&tab.model);
    let deep = model::is_orchestrator(&tab.model);
    let name = if deep && !app.economy { name.replacen("deepclaude", "claude", 1) } else { name };
    let (icon, color) = effort(&app.effort, t);
    let mut which = vec![ink(format!("{name} ▾"), t.white).action("models")];
    if deep && app.economy {
        which.push(ink(" economy", t.green).action("models"));
    }
    let level = if app.effort == "xhigh" { "very high" } else { &app.effort };
    which.extend([seg("  "), ink(icon, t.yellow).action("effort"), ink(format!(" {level}"), color).action("effort")]);

    let context = |cells: usize| {
        if tab.context_used == 0 {
            return vec![ink("ctx —", t.dim)];
        }
        let share = (tab.context_used as f64 / tab.context_window.max(1) as f64).min(1.0);
        let full = ((share * cells as f64).round() as usize).max(1);
        let color = if share > 0.9 {
            t.red
        } else if share > 0.7 {
            t.yellow
        } else {
            t.green
        };
        vec![
            ink("ctx ", t.dim),
            ink("━".repeat(full), color),
            ink("━".repeat(cells - full), t.line),
            ink(format!(" {}", compact(tab.context_used)), t.text),
            ink(format!("/{}", compact(tab.context_window)), t.dim),
        ]
    };

    let idle = tab.tokens_in + tab.tokens_out == 0;
    let count = format!("↑{} ↓{}", compact(tab.tokens_in), compact(tab.tokens_out));
    let mut tokens = vec![ink(count, if idle { t.dim } else { t.text })];
    if tab.tokens_in > 0 {
        let hit = tab.cache_read as f64 / tab.tokens_in as f64;
        let color = if hit >= 0.5 {
            t.green
        } else if hit > 0.0 {
            t.yellow
        } else {
            t.dim
        };
        tokens.push(ink(format!("  {}{:.0}%", I.flash, hit * 100.0), color));
    }

    let spent = |l: &Level| match (&app.deepseek, &app.free) {
        (Some(d), _) => deepseek(d, tab.cost_usd.unwrap_or(0.0), t, now),
        (_, Some(f)) => {
            let color = if f.used >= f.limit {
                t.red
            } else if f.used >= f.warn_at {
                t.yellow
            } else {
                t.green
            };
            vec![ink(format!("{} free {}/{}", I.gauge, f.used, f.limit), color)]
        }
        _ => plan(app.limits.as_ref(), t, l, now),
    };
    let update = |l: &Level| match &app.update {
        Some(new) => vec![ink(format!("{} update {}", I.update, one_line(new)), t.accent).bold().action("run:update")],
        None if l.idle_update => vec![ink(I.update, t.dim).action("run:update")],
        None => vec![],
    };
    let branch = tab.branch.iter().map(|b| ink(format!("{} {}", I.branch, one_line(b)), t.purple)).collect::<Vec<_>>();
    let join = |groups: Vec<Vec<Seg>>| {
        let mut all: Vec<Seg> = vec![];
        for group in groups.into_iter().filter(|g| !g.is_empty()) {
            if !all.is_empty() {
                all.push(seg("   "));
            }
            all.extend(group);
        }
        all
    };
    // From the fullest to the barest: the first that fits.
    let full = Level {
        resets: true,
        tokens: true,
        branch: true,
        session: true,
        hint: " commands",
        cells: 10,
        idle_update: true,
    };
    let short = Level { hint: "", ..full };
    let levels = [
        full,
        short,
        Level { resets: false, cells: 8, ..short },
        Level { resets: false, tokens: false, cells: 8, ..short },
        Level { resets: false, tokens: false, branch: false, cells: 6, ..short },
        Level { resets: false, tokens: false, branch: false, session: false, cells: 6, ..short },
        Level { resets: false, tokens: false, branch: false, session: false, cells: 6, idle_update: false, ..short },
    ];
    let mut segs = vec![];
    for (i, l) in levels.iter().enumerate() {
        let groups = vec![
            pill.clone(),
            which.clone(),
            context(l.cells),
            if l.tokens { tokens.clone() } else { vec![] },
            spent(l),
        ];
        let left = [vec![seg(" ")], join(groups), vec![seg(" ")]].concat();
        let hint = vec![ink("^k", t.text).bold().action("palette"), ink(l.hint, t.dim).action("palette")];
        let right =
            [join(vec![if l.branch { branch.clone() } else { vec![] }, update(l), hint]), vec![seg(" ")]].concat();
        let fits = width_of(&left) + width_of(&right) < cols;
        if fits || i == levels.len() - 1 {
            segs = if fits { spread(left, right, cols, bg) } else { fit(left, cols, bg) };
            break;
        }
    }
    row(paint(segs, Some(bg))).bg(bg)
}

/// "balance $1.97 · conversation $0.004 · peak 2× until 07:00"
fn deepseek(d: &DeepseekInfo, cost: f64, t: &Theme, now: i64) -> Vec<Seg> {
    let (shown, color) = match d.balance {
        None => ("—".into(), t.dim),
        Some(b) => (
            format!("${b:.2}"),
            if b < 0.5 {
                t.red
            } else if b < 1.0 {
                t.yellow
            } else {
                t.green
            },
        ),
    };
    let until = chrono::DateTime::parse_from_rfc3339(&d.until).map_or(now, |at| at.timestamp_millis());
    let soon = until - now < 20 * 3_600_000;
    let when = format::local(until).format(if soon { "%H:%M" } else { "%a %H:%M" });
    let peak = if d.peak {
        ink(format!("peak 2× until {when}"), t.yellow).bold()
    } else {
        ink(format!("off-peak until {when}"), t.green)
    };
    let segs = [
        ink(format!("{} balance ", I.gauge), t.dim),
        ink(shown, color),
        ink(" · conversation ", t.dim),
        ink(usd(cost), t.text),
        ink(" · ", t.dim),
        peak,
    ];
    segs.into_iter().map(|s| s.action("usage")).collect()
}

/// "session ━━━ 33% ↻4h   week ━━━ 54% ↻thu"; dim when it was read over an hour ago.
fn plan(limits: Option<&PlanLimits>, t: &Theme, level: &Level, now: i64) -> Vec<Seg> {
    let Some(l) = limits.filter(|l| l.session.or(l.week).is_some()) else {
        return vec![ink(format!("{} plan —", I.gauge), t.dim).action("usage")];
    };
    let old = now - l.at > 3_600_000;
    let part = |label: &str, used: Option<f64>, resets: Option<i64>| {
        let Some(used) = used else { return vec![] };
        // A window that ended since then starts from zero.
        let used = if resets.is_some_and(|at| at * 1000 < now) { 0.0 } else { used };
        let color = if old { t.dim } else { t.level(used) };
        let full = (used.min(1.0) * 6.0).round() as usize;
        let mut segs = vec![
            ink(format!("{label} "), t.dim),
            ink("━".repeat(full), color),
            ink("━".repeat(6 - full), t.line),
            ink(format!(" {:.0}%", used * 100.0), color),
        ];
        if let Some(at) = resets.filter(|at| level.resets && at * 1000 > now) {
            segs.push(ink(format!(" {} {}", I.reset, resets_in(at, now)), t.dim));
        }
        segs
    };
    let mut segs = if level.session { part("session", l.session, l.session_resets) } else { vec![] };
    let week = part("week", l.week, l.week_resets);
    if !segs.is_empty() && !week.is_empty() {
        segs.push(seg("   "));
    }
    segs.extend(week);
    segs.into_iter().map(|s| s.action("usage")).collect()
}

/// Above the message box: the message this one answers.
pub fn reply_bar(author: &str, excerpt: &str, cols: usize, t: &Theme) -> Vec<Row> {
    let left =
        vec![ink(format!(" {} ", I.reply), t.bg).bg(t.accent).bold(), ink(format!(" replying to {author}"), t.text)];
    let close = vec![ink(format!(" {} ", I.close), t.red).action("unreply")];
    let quote = vec![ink(" ▎ ", t.accent), ink(one_line(excerpt), t.dim)];
    vec![row(spread(left, close, cols, t.tool_bg)).bg(t.tool_bg), row(fit(quote, cols, t.tool_bg)).bg(t.tool_bg)]
}

/// While a sent message is being edited: what sending it will do, whole.
pub fn edit_bar(cols: usize, t: &Theme) -> Vec<Row> {
    let icon = ink(format!(" {} ", I.edit), t.bg).bg(t.yellow).bold();
    let margin = width(&icon.text);
    let cancel = vec![ink(format!(" {} cancel ", I.close), t.red).action("unedit")];
    let text = "editing a sent message: it and what followed will be replaced; changed files stay";
    let room = cols.saturating_sub(margin + width_of(&cancel) + 2).max(8);
    let line = |(i, text): (usize, Vec<Seg>)| {
        let left = [vec![if i == 0 { icon.clone() } else { spaces(margin) }, seg(" ")], text].concat();
        row(spread(left, if i == 0 { cancel.clone() } else { vec![] }, cols, t.tool_bg)).bg(t.tool_bg)
    };
    wrap(&[ink(text, t.text)], room).into_iter().enumerate().map(line).collect()
}

/// The box to write in.
pub struct Input<'a> {
    pub editor: &'a Editor,
    pub focused: bool,
    pub title: Option<&'a str>,
    pub placeholder: &'a str,
    pub hint: Vec<Seg>,
    pub max_lines: usize,
    /// At the right of the top border.
    pub corner: Vec<Seg>,
    /// Another colour for the border.
    pub border: Option<Color>,
    /// Drawn as dots.
    pub secret: bool,
}

pub fn input(v: Input, cols: usize, t: &Theme) -> Vec<Row> {
    let border = v.border.unwrap_or(if v.focused { t.accent } else { t.line });
    let inner = cols - 4;
    let room = inner - 3;
    let hidden: Editor;
    let editor = if v.secret {
        let dots = |text: &str| "•".repeat(graphemes(text).count());
        hidden = Editor { value: dots(&v.editor.value), cursor: dots(v.editor.before()).len() };
        &hidden
    } else {
        v.editor
    };
    // Broken at the edge and not between words, so that the cursor does not jump.
    let mut lines: Vec<Vec<Seg>> = vec![];
    let (mut at, mut cursor_line) = (0, 0);
    for line in editor.value.split('\n') {
        let (mut segs, mut used, mut text) = (vec![], 0, String::new());
        for g in graphemes(line) {
            if used + width(g) > room {
                segs.push(ink(std::mem::take(&mut text), t.text));
                lines.push(std::mem::take(&mut segs));
                used = 0;
            }
            // Pasted control characters would move the terminal's own cursor.
            let shown = if g == "\t" { " " } else { g };
            if v.focused && at == editor.cursor {
                segs.push(ink(std::mem::take(&mut text), t.text));
                segs.push(ink(shown, t.bg).bg(t.accent));
                cursor_line = lines.len();
            } else {
                text.push_str(shown);
            }
            used += width(shown);
            at += g.len();
        }
        segs.push(ink(text, t.text));
        if v.focused && at == editor.cursor {
            segs.push(ink("▌", t.accent));
            cursor_line = lines.len();
        }
        lines.push(segs);
        at += 1;
    }
    if editor.value.is_empty() {
        lines[0].push(ink(v.placeholder, t.dim));
    }
    let title = v.title.map(|title| ink(format!(" {title} "), t.yellow).bold());
    let taken = 3 + title.iter().map(|s| width(&s.text)).sum::<usize>();
    let corner = if width_of(&v.corner) + taken < cols { v.corner } else { vec![] };
    let mut top = vec![ink("╭─", border)];
    let line = cols.saturating_sub(taken + width_of(&corner));
    top.extend(title);
    top.push(ink("─".repeat(line), border));
    top.extend(corner);
    top.push(ink("╮", border));
    let boxed = |segs: Vec<Seg>| {
        let segs = [vec![ink("│ ", border)], fit(segs, inner, None), vec![ink(" │", border)]].concat();
        row(segs).action("focus:input")
    };
    let first = (cursor_line + 1).saturating_sub(v.max_lines);
    let mut rows = vec![row(top)];
    for (i, line) in lines.into_iter().enumerate().skip(first).take(v.max_lines) {
        let mark = if i == 0 { ink("❯ ", t.accent) } else { seg("  ") };
        rows.push(boxed([vec![mark], line].concat()));
    }
    rows.push(boxed(v.hint));
    rows.push(row(vec![ink(format!("╰{}╯", "─".repeat(cols - 2)), border)]));
    rows
}

pub fn hint(t: &Theme, items: &[(&str, &str)]) -> Vec<Seg> {
    items.iter().flat_map(|(key, label)| [ink(*key, t.accent), ink(format!(" {label}   "), t.dim)]).collect()
}

/// A rounded box of `wide` columns in the middle of `cols`.
pub fn boxed(title: &str, body: Vec<Row>, cols: usize, wide: usize, t: &Theme) -> Vec<Row> {
    let margin = spaces(cols.saturating_sub(wide) / 2);
    let title = ink(format!(" {title} "), t.accent).bold();
    let line = "─".repeat((wide - 3).saturating_sub(width(&title.text)));
    let mut rows = vec![row(vec![margin.clone(), ink("╭─", t.accent), title, ink(format!("{line}╮"), t.accent)])];
    for r in body {
        let mut segs = vec![margin.clone(), ink("│ ", t.accent)];
        segs.extend(fit(paint(r.segs, r.bg), wide - 4, r.bg));
        segs.push(ink(" │", t.accent));
        rows.push(Row { segs, bg: None, action: r.action });
    }
    rows.push(row(vec![margin, ink(format!("╰{}╯", "─".repeat(wide - 2)), t.accent)]));
    rows
}

/// The part of a list of `len` that shows `index` in `max` rows.
pub fn window(index: usize, len: usize, max: usize) -> std::ops::Range<usize> {
    let start = (index + 1).saturating_sub(max).min(len.saturating_sub(max));
    start..(start + max).min(len)
}

/// A list with one marked: its label and its detail, and `<action>:<i>` for a click.
pub fn list(items: &[(String, String)], index: usize, cols: usize, max: usize, action: &str, t: &Theme) -> Vec<Row> {
    let one = |i: usize| {
        let (label, detail) = &items[i];
        let on = i == index;
        let left = vec![ink(if on { "▸ " } else { "  " }, t.accent), ink(label, if on { t.white } else { t.text })];
        // The label first: a long description is what gets cut.
        let room = cols.saturating_sub(width_of(&left) + 2).max(8);
        let detail = ink(crate::text::cut(detail, room), t.dim);
        row(spread(left, vec![detail], cols, None)).bg(on.then_some(t.selected)).action(format!("{action}:{i}"))
    };
    window(index, items.len(), max).map(one).collect()
}

pub fn paragraph(text: &str, cols: usize, color: Color) -> Vec<Row> {
    wrap_rows(&[ink(crate::text::sanitize(text), color)], cols)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::plain;
    use crate::theme::THEMES;

    fn draw(editor: &Editor, cols: usize) -> Vec<String> {
        let hint = vec![];
        let v = Input {
            editor,
            focused: true,
            title: None,
            placeholder: "ask",
            hint,
            max_lines: 3,
            corner: vec![],
            border: None,
            secret: false,
        };
        plain(&input(v, cols, &THEMES[0]))
    }

    #[test]
    fn the_box_follows_the_cursor() {
        assert_eq!(
            draw(&Editor::default(), 14),
            ["╭────────────╮", "│ ❯ ▌ask     │", "│            │", "╰────────────╯"]
        );
        let long = draw(&Editor::at_end("a\nb\nc\ndefghijklm"), 14);
        assert_eq!(&long[1..4], ["│   c        │", "│   defghij  │", "│   klm▌     │"]);
    }

    #[test]
    fn a_secret_is_never_drawn() {
        let editor = Editor::at_end("sk-é");
        let v = Input {
            editor: &editor,
            focused: true,
            title: None,
            placeholder: "",
            hint: vec![],
            max_lines: 1,
            corner: vec![],
            border: None,
            secret: true,
        };
        assert_eq!(plain(&input(v, 20, &THEMES[0]))[1], "│ ❯ ••••▌          │");
    }

    #[test]
    fn the_marked_entry_is_always_shown() {
        assert_eq!((window(0, 10, 3), window(5, 10, 3), window(9, 10, 3), window(1, 2, 3)), (0..3, 3..6, 7..10, 0..2));
    }

    #[test]
    fn when_the_plan_starts_again() {
        assert_eq!(
            (resets_in(90 * 60, 0), resets_in(300, 0), resets_in(0, 5000)),
            ("2h".into(), "5m".into(), "0m".into())
        );
    }

    #[test]
    fn the_bar_offers_a_newer_version_even_when_narrow() {
        let app = |update: Option<&str>| AppInfo {
            version: "0.1.0",
            tabs: vec![],
            active: 0,
            theme: "onyx".into(),
            effort: "low".into(),
            agent: phx_engine::wire::AgentName { id: String::new(), name: "default".into() },
            details: false,
            redact: true,
            tickets: true,
            limits: None,
            deepseek: None,
            free: None,
            economy: false,
            agent_events: 0,
            models: vec![],
            update: update.map(Into::into),
        };
        let tab = TabInfo {
            id: "t".into(),
            cwd: "/x".into(),
            name: "x".into(),
            branch: None,
            session_id: None,
            busy: false,
            thinking: false,
            mode: Mode::Agent,
            model: "opus".into(),
            model_label: "opus".into(),
            permission: None,
            queue: vec![],
            held: false,
            tasks: vec![],
            context_used: 0,
            context_window: 200_000,
            tokens_in: 0,
            tokens_out: 0,
            cache_read: 0,
            since: None,
            files: vec![],
            mcp: vec![],
            cost_usd: None,
        };
        let bar = |update, cols| status(&app(update), &tab, cols, &THEMES[0], "", 0);
        for cols in [160, 90] {
            let new = bar(Some("0.2.0"), cols);
            let offer = new.segs.iter().find(|s| s.text.contains("update 0.2.0"));
            assert_eq!(
                offer.and_then(|s| s.action.as_deref()),
                Some("run:update"),
                "{:?}",
                plain(std::slice::from_ref(&new))
            );
        }
        assert!(!plain(&[bar(None, 160)])[0].contains("update"));
    }
}
