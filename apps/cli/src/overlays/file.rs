//! A `.md` file open to edit: an agent, a ticket, a flow, a note, or the names to hide.
use super::Look;
use crate::icons::I;
use crate::text::{Row, ink, row};
use crate::view::chrome::paragraph;

pub fn rows(label: &str, error: Option<&str>, note: bool, busy: bool, agent: bool, look: &Look) -> Vec<Row> {
    let t = look.t;
    let wide = look.cols.saturating_sub(8).max(40);
    let inner = wide - 4;
    let Some(code) = look.file else { return vec![] };
    let status = if busy {
        vec![row(vec![ink("fixing…", t.yellow)])]
    } else {
        error.map(|e| paragraph(e, inner, t.red)).unwrap_or_default()
    };
    let mut body = code.window(inner, look.height.saturating_sub(5 + status.len()).max(5), t);
    body.extend(status);
    let foot = if note {
        "^s save · ^r fix with Claude · ^z undo fix · esc save and back"
    } else {
        "^s save · esc back without saving"
    };
    body.push(row(vec![ink(foot, t.dim)]));
    let title = match (note, agent) {
        (true, _) => format!("note · {}", label.trim_end_matches(".md")),
        (_, true) => format!("{} agent", I.agent),
        _ => format!("{} {label}", I.edit),
    };
    look.boxed(&title, body, wide)
}
