//! The boxes over the chat. Those of the engine (lists, questions, files) come in the patches; the others are the
//! terminal's own.
mod agents;
mod dashboard;
mod file;
mod history;
pub mod learning;
mod lists;
mod models;
pub mod reader;
mod simple;
mod source;
mod tickets;

use crate::editor::Editor;
use crate::state::State;
use crate::text::{Row, Seg, ink, seg};
use crate::theme::Theme;
use crate::view::code::Code;
use phx_domain::tickets::{Status, Ticket};
use phx_engine::AgentFile;
use phx_engine::wire::Overlay;
use phx_pages::library::Book;
use phx_usage::{dashboard::Dashboard, today::Today};
use ratatui::style::Color;
use std::path::PathBuf;

pub use history::{HistoryTab, requests_scroll, tickets_scroll};
pub use simple::Entry;

/// What the terminal opens by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Own {
    Palette { query: String },
    Help,
    Dashboard(Box<Dashboard>),
    History { day: Today, tab: HistoryTab, scroll: usize },
    Source { path: PathBuf, line: usize },
    Reader(reader::Reader),
    Learning(Box<learning::Learning>),
}

impl Own {
    /// It takes the whole window.
    pub fn is_page(&self) -> bool {
        matches!(self, Self::Reader(_) | Self::Learning(_))
    }
}

pub struct Look<'a> {
    pub t: &'a Theme,
    pub state: &'a State,
    /// The pane of the chat, and its height.
    pub cols: usize,
    pub height: usize,
    /// The entry marked in a list.
    pub index: usize,
    pub agents: &'a [AgentFile],
    /// Of the project in use.
    pub tickets: &'a [Ticket],
    pub books: &'a [Book],
    pub entries: &'a [Entry],
    /// What is being written in a question, and in a file.
    pub answer: &'a Editor,
    pub file: Option<&'a Code>,
    pub now: i64,
    pub spinner: &'a str,
    /// How the measurement of the learning panel goes.
    pub measuring: Option<&'a str>,
}

impl Look<'_> {
    /// Columns of a small box, and inside it.
    fn small(&self) -> (usize, usize) {
        let wide = self.cols.saturating_sub(4).min(72);
        (wide, wide - 4)
    }

    /// Of a box with columns inside.
    fn large(&self) -> (usize, usize) {
        let wide = self.cols.saturating_sub(4).min(96);
        (wide, wide - 4)
    }

    fn boxed(&self, title: &str, body: Vec<Row>, wide: usize) -> Vec<Row> {
        crate::view::chrome::boxed(title, body, self.cols, wide, self.t)
    }
}

/// Closed by any key.
pub fn is_plain(own: Option<&Own>, engine: Option<&Overlay>) -> bool {
    matches!(own, Some(Own::Help | Own::Dashboard(_)))
        || own.is_none() && matches!(engine, Some(Overlay::Usage { .. } | Overlay::Report { .. }))
}

pub fn shown_tickets(all: &[Ticket], closed: bool) -> Vec<&Ticket> {
    all.iter().filter(|t| (t.status != Status::Open) == closed).collect()
}

pub fn own_rows(own: &Own, look: &Look) -> Vec<Row> {
    match own {
        Own::Palette { query } => simple::palette(query, look),
        Own::Help => simple::help(look),
        Own::Dashboard(d) => dashboard::rows(d, look),
        Own::History { day, tab, scroll } => history::rows(day, *tab, *scroll, look),
        Own::Source { path, line } => source::rows(path, *line, look),
        Own::Reader(r) => reader::rows(r, look),
        Own::Learning(o) => learning::rows(o, look),
    }
}

pub fn engine_rows(overlay: &Overlay, look: &Look) -> Vec<Row> {
    match overlay {
        Overlay::Prompt { name, title, secret, error, .. } => {
            simple::prompt(name, title, *secret, error.as_deref(), look)
        }
        Overlay::File { label, error, note, busy, agent, .. } => {
            file::rows(label, error.as_deref(), *note, *busy, *agent, look)
        }
        Overlay::Models => models::rows(look),
        Overlay::Agents => agents::rows(look),
        Overlay::Tickets { all } => tickets::rows(*all, look),
        Overlay::Flows { list } => lists::flows(list, look),
        Overlay::Notes { list } => lists::notes(list, look),
        Overlay::Usage { text, error } => simple::report("plan usage", text.as_deref(), error.as_deref(), look),
        Overlay::Report { title, text } => simple::report(title, text.as_deref(), None, look),
    }
}

// ---- pieces they share

fn rule(cols: usize, t: &Theme) -> Row {
    crate::text::row(vec![ink("─".repeat(cols), t.line)])
}

/// A label on a colour.
fn button(text: String, color: Color, action: String, t: &Theme) -> Seg {
    ink(text, t.bg).bg(color).bold().action(action)
}

/// " ⏎  use    "
fn key(k: &str, label: &str, color: Color, action: String, t: &Theme) -> [Seg; 3] {
    [button(format!(" {k} "), color, action.clone(), t), ink(format!(" {label}"), t.text).action(action), seg("    ")]
}

/// The mark of the entry in the list with the keyboard.
fn mark(on: bool, t: &Theme) -> Seg {
    ink(if on { "▸ " } else { "  " }, t.accent)
}
