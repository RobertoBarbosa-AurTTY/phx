//! Where everything goes on the screen, and what a click at each place does.
//!
//! From the top: the tabs (2 rows); the side panel beside the chat (after a blank row), the logs, the suggestions, the
//! bars and the message box; and the status bar.
use crate::app::{App, Focus};
use crate::icons::I;
use crate::links::Links;
use crate::overlays::{self, Look, Own};
use crate::text::{Action, Row, Seg, blank, fit, ink, paint, row, seg, width};
use crate::view::chat::{self, Chat};
use crate::view::chrome::{self, Input, hint};
use crate::view::{logs, select, sidebar, team};
use phx_base::format::now_ms;
use phx_domain::model;
use phx_domain::state::Block;
use ratatui::buffer::Buffer;
use ratatui::style::{Modifier, Style};

pub const FRAMES: [&str; 10] = ["·", "✢", "✳", "✶", "✻", "✽", "✻", "✶", "✳", "✢"];
/// The row of the first line of the chat.
pub const CHAT_TOP: usize = 3;

struct Hit {
    y: usize,
    from: usize,
    to: usize,
    action: Action,
}

struct Placed {
    x: usize,
    y: usize,
    segs: Vec<Seg>,
}

#[derive(Default)]
pub struct Screen {
    pub cols: usize,
    pub sidebar: usize,
    pub chat_x: usize,
    pub chat_cols: usize,
    /// Rows of the chat, and of the logs under it.
    pub chat_h: usize,
    pub logs_h: usize,
    /// The line of the chat at the top.
    pub start: usize,
    pub scroll: usize,
    pub max_scroll: usize,
    pub chat: Chat,
    placed: Vec<Placed>,
    /// Those of a segment come before that of its row.
    hits: Vec<Hit>,
}

impl Screen {
    pub fn build(app: &App) -> Self {
        let (cols, height) = (app.size.0.max(40), app.size.1.max(12));
        let (t, state, now) = (&app.theme, &app.state, now_ms());
        let mut s = Self { cols, ..Self::default() };
        if let Some(reason) = &app.lock {
            s.curtain(reason, height, app);
            return s;
        }
        let tab = &state.tab;
        let spinner = FRAMES[app.tick % FRAMES.len()];
        let middle = height - 3;
        // A book takes the whole window.
        let whole = matches!(app.own, Some(Own::Reader(_)));
        s.sidebar = if whole || !app.sidebar || cols < 80 { 0 } else { (cols / 5).clamp(26, 34) };
        s.chat_x = if s.sidebar > 0 { s.sidebar + 1 } else { 0 };
        s.chat_cols = cols - s.chat_x;
        let inner = s.chat_cols - 4;

        // ---- what is under the chat
        let covered = app.own.is_some() || state.overlay.is_some();
        let compose = app.compose();
        let mut below: Vec<Row> = vec![];
        if !whole {
            let two = |r: Row| Row {
                segs: [vec![seg("  ")], paint(fit(r.segs, inner, r.bg.or(Some(t.panel))), r.bg.or(Some(t.panel)))]
                    .concat(),
                bg: None,
                action: r.action,
            };
            let list = if covered {
                vec![]
            } else {
                chrome::list(&app.suggest.items, app.suggest.index, inner, 8, "suggest", t)
            };
            below.extend(list.into_iter().map(two));
            if !compose.pictures.is_empty() {
                let mut segs = vec![seg("  ")];
                for (i, p) in compose.pictures.iter().enumerate() {
                    segs.push(ink(format!(" {} ", I.image), t.accent).bg(t.tool_bg));
                    let about = format!("image {} · {}×{} · {} ", i + 1, p.width, p.height, p.size());
                    segs.push(ink(about, t.text).bg(t.tool_bg));
                    segs.push(ink(format!("{} ", I.close), t.red).bg(t.tool_bg).action(format!("rmimg:{i}")));
                    segs.push(seg("  "));
                }
                segs.push(ink("⌫ removes the last one", t.dim));
                below.push(row(segs));
            }
            if let Some(q) = &compose.reply {
                below.extend(chrome::reply_bar(&q.author, &q.excerpt, s.chat_cols, t));
            }
            if app.editing().is_some() {
                below.extend(chrome::edit_bar(s.chat_cols, t));
            }
            below.extend(team::bar(&state.blocks, s.chat_cols, t, spinner, now));
            let one = |r: Row| Row { segs: [vec![seg(" ")], r.segs].concat(), ..r };
            below.extend(s.input(app, covered).into_iter().map(one));
        }
        s.logs_h = if whole || state.logs.is_none() { 0 } else { (middle * 38 / 100).clamp(6, 18) };
        s.chat_h = (middle).saturating_sub(below.len() + s.logs_h + 1).max(3);

        // ---- the chat
        let links = Links { cwd: tab.cwd.as_ref(), books: &app.books, color: t.blue };
        let options = chat::Options {
            t,
            links: &links,
            previews: &app.previews,
            selected: app.selected.as_deref().filter(|_| app.focus == Focus::Chat),
            spinner,
            tick: app.tick,
            now,
            copied: app.copied.as_deref(),
            details: state.app.details,
            expanded: &app.expanded,
            edit: app.edit.as_ref(),
        };
        let mut chat = chat::chat(tab, &state.blocks, inner, &options, &app.cache);
        let total = chat.rows.len();
        s.max_scroll = total.saturating_sub(s.chat_h);
        s.scroll = app.scroll.min(s.max_scroll);
        if let Some(line) = chat.cursor.filter(|_| app.follow_cursor) {
            let top = total.saturating_sub(s.chat_h + s.scroll);
            if line < top + 1 {
                s.scroll = (total + 1).saturating_sub(s.chat_h + line).min(s.max_scroll);
            } else if line + 1 >= top + s.chat_h {
                s.scroll = total.saturating_sub(line + 2);
            }
        }
        s.start = total.saturating_sub(s.chat_h + s.scroll);

        // ---- from here on, drawing
        s.put(chrome::header(&state.app, cols, t, spinner), 0, 0, cols);
        if s.sidebar > 0 {
            let open = overlays::shown_tickets(&app.tickets, false);
            let view = sidebar::Sidebar {
                focused: app.focus == Focus::Sidebar,
                tickets: state.app.tickets.then_some(open),
                conversations: &app.conversations,
                confirm: app.confirm.as_deref(),
                started: !state.blocks.is_empty(),
                now,
            };
            let rows = sidebar::sidebar(tab, &view, s.sidebar, middle, t);
            let side = |r: Row| Row { bg: r.bg.or(Some(t.panel)), ..r };
            s.put(rows.into_iter().map(side).collect(), 0, 2, s.sidebar);
            s.put(vec![row(vec![ink("│", t.line)]).bg(t.panel); middle], s.sidebar, 2, 1);
        }
        let look = Look {
            t,
            state,
            cols: s.chat_cols,
            height: s.chat_h,
            index: app.index,
            agents: &app.agents,
            tickets: &app.tickets,
            books: &app.books,
            entries: &app.entries(),
            answer: &app.answer,
            file: app.file.as_ref(),
            now,
        };
        let over = match (&app.own, &state.overlay) {
            (Some(own), _) => Some(overlays::own_rows(own, &look)),
            (None, Some(overlay)) => Some(overlays::engine_rows(overlay, &look)),
            _ => None,
        };
        if let Some(rows) = over {
            // Air above a box, while there is room; a page fills it all.
            let air = if whole { 1 } else { (s.chat_h + 1).saturating_sub(rows.len()).clamp(1, 3) };
            let rows = std::iter::repeat_n(blank(), air).chain(rows).take(s.chat_h + 1).collect();
            s.put(rows, s.chat_x, CHAT_TOP - 1, s.chat_cols);
        } else {
            let end = (s.start + s.chat_h).min(total);
            let mut rows: Vec<Row> = (s.start..end).map(|i| s.chat_row(&mut chat, i, app)).collect();
            if s.scroll > 0 && rows.len() == s.chat_h {
                let text = format!("  ↓ {} lines below · click, End or esc goes to the end", s.scroll);
                rows.pop();
                rows.push(row(vec![ink(text, t.accent).bold()]).action("bottom"));
            }
            s.put(rows, s.chat_x, CHAT_TOP, s.chat_cols);
        }
        if let Some(info) = state.logs.as_ref().filter(|_| s.logs_h > 0) {
            let rows = logs::rows(info, &state.lines, &app.logs, app.focus == Focus::Logs, inner, s.logs_h, t, &links);
            let sides = |r: Row| Row {
                action: r.action.clone(),
                bg: None,
                segs: [vec![seg("  ")], fit(r.filled(None), inner, t.code_bg)].concat(),
            };
            s.put(rows.into_iter().map(sides).collect(), s.chat_x, CHAT_TOP + s.chat_h, s.chat_cols);
        }
        s.put(below, s.chat_x, CHAT_TOP + s.chat_h + s.logs_h, s.chat_cols);
        s.put(vec![chrome::status(&state.app, tab, cols, t, spinner, now)], 0, height - 1, cols);
        s.chat = chat;
        s
    }

    /// A line of the chat as printed: two columns of margin, and what is selected in it.
    fn chat_row(&self, chat: &mut Chat, i: usize, app: &App) -> Row {
        let r = chat.rows[i].clone();
        let action = r.action.clone();
        let segs = self.with_margin(r);
        let segs = match app.selection.and_then(|sel| sel.columns(i)) {
            Some(cols) => select::highlight(segs, cols, app.theme.selected, app.theme.white),
            None => segs,
        };
        Row { segs, bg: None, action }
    }

    fn with_margin(&self, r: Row) -> Vec<Seg> {
        let bg = r.bg;
        [vec![seg("  ")], fit(r.filled(None), self.chat_cols - 4, bg), vec![seg("  ")]].concat()
    }

    /// The line of the chat under the mouse, for the text that is selected.
    pub fn line(&self, i: usize) -> Option<Vec<Seg>> {
        self.chat.rows.get(i).map(|r| self.with_margin(r.clone()))
    }

    fn input(&self, app: &App, covered: bool) -> Vec<Row> {
        let (t, tab, compose) = (&app.theme, &app.state.tab, app.compose());
        let marked = app.selected.as_deref().and_then(|s| s.strip_prefix("msg:")).filter(|_| app.focus == Focus::Chat);
        let marked = marked.and_then(|id| app.state.block(id));
        let model = tab.model.as_str();
        let who = match model {
            m if model::is_grok(m) => "Grok",
            "deepclaude-pro" => "DeepSeek Pro",
            "deepclaude-flash" => "DeepSeek Flash",
            m if model::is_deepseek(m) => "DeepSeek",
            m if model::is_free(m) => "DeepSeek Free",
            _ => "Claude",
        };
        let placeholder = match marked {
            _ if app.edit.is_some() => "editing code in the bubble above · ctrl+s saves · esc cancels".into(),
            _ if tab.permission.is_some() => "answer the request above: y / Y / n / e".into(),
            _ if compose.reply.is_some() => "question about the marked message…".into(),
            Some(block) => {
                let mine = matches!(block, Block::User(b) if b.uuid.is_some()) && !tab.busy;
                format!(
                    "r replies to the marked message · ⏎ too · {}esc goes back",
                    if mine { "e edits it · " } else { "" }
                )
            }
            _ if tab.busy => "keep typing: the message will be queued".into(),
            _ if compose.aside => "side question · dropped when back in context".into(),
            _ => format!("ask {who} something…"),
        };
        let esc = if app.editing().is_some() && !tab.busy {
            "cancel the edit"
        } else if compose.reply.is_some() {
            "drop the reply"
        } else {
            "cancel"
        };
        let corner = if compose.aside { ink(" aside ", t.bg).bg(t.yellow).bold() } else { ink(" context ", t.text) };
        let input = Input {
            editor: &compose.editor,
            focused: app.focus == Focus::Input && !covered && tab.permission.is_none() && app.edit.is_none(),
            title: None,
            placeholder: &placeholder,
            hint: hint(t, &[("@", "file"), ("/", "command"), ("!", "shell"), ("⇧⏎", "new line"), ("esc", esc)]),
            max_lines: 6,
            corner: vec![corner.action("aside:toggle")],
            border: compose.aside.then_some(t.yellow),
            secret: false,
        };
        chrome::input(input, self.chat_cols - 2, t)
    }

    /// What focus mode shows in the place of everything.
    fn curtain(&mut self, reason: &str, height: usize, app: &App) {
        let t = &app.theme;
        let text = format!(" modo foco: {reason} ");
        let fog = |n: usize| ink("░".repeat(n), t.dim);
        let mut rows = vec![row(vec![fog(self.cols)]); height];
        let left = self.cols.saturating_sub(width(&text)) / 2;
        let right = self.cols.saturating_sub(left + width(&text));
        rows[height / 2] = row(vec![fog(left), ink(text, t.white).bold(), fog(right)]);
        self.put(rows, 0, 0, self.cols);
    }

    fn put(&mut self, rows: Vec<Row>, x: usize, y: usize, cols: usize) {
        for (i, r) in rows.into_iter().enumerate() {
            let (y, bg, whole) = (y + i, r.bg, r.action.clone());
            let segs = paint(fit(r.segs, cols, bg), bg);
            let mut at = x;
            for s in &segs {
                let to = at + width(&s.text);
                self.hits.extend(s.action.clone().map(|action| Hit { y, from: at, to, action }));
                at = to;
            }
            self.hits.extend(whole.map(|action| Hit { y, from: x, to: x + cols, action }));
            self.placed.push(Placed { x, y, segs });
        }
    }

    /// The action there, and the column where it starts.
    pub fn hit(&self, x: usize, y: usize) -> Option<(Action, usize)> {
        let hit = self.hits.iter().find(|h| h.y == y && (h.from..h.to).contains(&x))?;
        Some((hit.action.clone(), hit.from))
    }

    pub fn draw(&self, to: &mut Buffer, bg: ratatui::style::Color) {
        let area = to.area;
        to.set_style(area, Style::new().bg(bg));
        for p in &self.placed {
            let mut x = p.x;
            for s in &p.segs {
                let room = usize::from(area.width).saturating_sub(x);
                if p.y >= usize::from(area.height) || room == 0 {
                    break;
                }
                let mut style = Style::new().bg(s.bg.unwrap_or(bg));
                style.fg = s.fg;
                for (on, is) in
                    [(s.bold, Modifier::BOLD), (s.italic, Modifier::ITALIC), (s.underline, Modifier::UNDERLINED)]
                {
                    style = if on { style.add_modifier(is) } else { style };
                }
                to.set_stringn(x as u16, p.y as u16, &s.text, room, style);
                x += width(&s.text);
            }
        }
    }

    /// Without colours, for the tests.
    #[cfg(test)]
    pub fn plain(&self, cols: u16, rows: u16) -> Vec<String> {
        let mut buffer = Buffer::empty(ratatui::layout::Rect::new(0, 0, cols, rows));
        self.draw(&mut buffer, ratatui::style::Color::Reset);
        let line = |y| (0..cols).map(|x| buffer[(x, y)].symbol()).collect::<String>().trim_end().to_string();
        (0..rows).map(line).collect()
    }
}
