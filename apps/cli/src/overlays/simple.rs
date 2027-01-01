//! The small ones: the palette, a question, the help and a report.
use super::{Look, rule};
use crate::text::Row;
use crate::text::markdown::{Options, markdown};
use crate::text::{blank, ink, left, row};
use crate::view::chrome::{self, Input, hint, list, paragraph};

/// An entry of the palette: what it says, its shortcut, and the action of [`crate::app`] it runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub label: String,
    pub detail: String,
    pub action: String,
}

pub fn palette(query: &str, look: &Look) -> Vec<Row> {
    let (t, (wide, inner)) = (look.t, look.small());
    let mut body = vec![row(vec![ink("❯ ", t.accent), ink(query, t.white), ink("▌", t.accent)]), rule(inner, t)];
    let items: Vec<_> = look.entries.iter().map(|e| (e.label.clone(), e.detail.clone())).collect();
    body.extend(list(&items, look.index, inner, look.height.saturating_sub(8).max(3), "palette", t));
    if items.is_empty() {
        body.push(row(vec![ink("  nothing found", t.dim)]));
    }
    look.boxed("commands", body, wide)
}

pub fn prompt(name: &str, title: &str, secret: bool, error: Option<&str>, look: &Look) -> Vec<Row> {
    let (t, (wide, inner)) = (look.t, look.small());
    let mut body = paragraph(title, inner, t.text);
    body.push(blank());
    let input = Input {
        editor: look.answer,
        focused: true,
        title: None,
        placeholder: "",
        hint: hint(t, &[("⏎", "confirm"), ("esc", "cancel")]),
        max_lines: 1,
        corner: vec![],
        border: None,
        secret,
    };
    body.extend(chrome::input(input, inner, t).into_iter().map(|r| Row { action: None, ..r }));
    body.extend(error.into_iter().flat_map(|e| paragraph(e, inner, t.red)));
    look.boxed(name, body, wide)
}

const KEYS: [(&str, &str); 29] = [
    ("⏎", "send"),
    ("⇧⏎ / alt+⏎", "new line"),
    ("esc esc / ^c", "stop the answer"),
    ("tab", "focus input → sidebar → chat"),
    ("⇧tab", "AGENT / CHAT mode"),
    ("↑ ↓", "history (input) · navigate (chat)"),
    ("⏎ in chat", "open tool · reply to message"),
    ("r in chat", "reply to the selected message"),
    ("e in chat", "edit the selected message you sent"),
    ("automatic", "a big session opens another, with a short summary"),
    ("right corner", "context / aside"),
    ("pgup / pgdn", "scroll the chat"),
    ("^n", "new conversation"),
    ("^d", "today's usage and savings"),
    ("^r", "installs the latest phx and starts it again"),
    ("^h", "today's history: time and place of each AI"),
    ("/test", "tests in watch: scoreboard ✓ ✗ and fix · no task, the agent looks"),
    ("alt+1…9", "switch tab"),
    ("^k", "command palette"),
    ("^g", "agents (focus, analytical, tutor…)"),
    ("^p", "notes: list, new and edit"),
    ("/library", "book reader: ←→ pages · links library:… in the chat open it"),
    ("/tickets", "tickets: done, cancel, reopen"),
    ("/flows", "rules and flows for every agent"),
    ("^b", "show/hide sidebar"),
    ("^t", "switch theme"),
    ("^q", "quit"),
    ("y Y n e", "answer a permission request"),
    ("@file", "mention file · /command · !shell"),
];

pub fn help(look: &Look) -> Vec<Row> {
    let (t, (wide, _)) = (look.t, look.small());
    let mut body: Vec<Row> =
        KEYS.iter().map(|(k, what)| row(vec![ink(left(k, 14), t.accent), ink(*what, t.text)])).collect();
    body.extend([blank(), row(vec![ink("Any key closes.", t.dim)])]);
    look.boxed("help", body, wide)
}

pub fn report(title: &str, text: Option<&str>, error: Option<&str>, look: &Look) -> Vec<Row> {
    let (t, (wide, inner)) = (look.t, look.small());
    let mut body = match (error, text) {
        (Some(error), _) => paragraph(error, inner, t.red),
        (_, Some(text)) => markdown(text, inner, t, &Options::default()),
        _ => paragraph(&format!("reading {title}…"), inner, t.dim),
    };
    body.extend([blank(), row(vec![ink("Any key closes.", t.dim)])]);
    look.boxed(title, body, wide)
}
