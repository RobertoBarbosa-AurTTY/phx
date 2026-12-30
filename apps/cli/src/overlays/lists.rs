//! The flows and the notes.
use super::{Look, button};
use crate::icons::I;
use crate::text::{Row, blank, ink, left, one_line, row, seg, width};
use crate::view::chrome::{hint, list, paragraph};
use phx_engine::wire::{FlowRow, NoteRow};

pub fn flows(all: &[FlowRow], look: &Look) -> Vec<Row> {
    let (t, (wide, inner)) = (look.t, look.small());
    let names = all.iter().map(|f| width(&f.name)).max().unwrap_or(0).max(6) + 2;
    let when = |f: &FlowRow| f.trigger.replace(" (rule for every agent)", "");
    let items: Vec<_> =
        all.iter().map(|f| (format!("{}{}", left(&f.name, names), one_line(&f.description)), when(f))).collect();
    let mut body = list(&items, look.index, inner, look.height.saturating_sub(16).max(3), "flowpick", t);
    if all.is_empty() {
        body.extend(paragraph("No flows yet. Create one with n.", inner, t.dim));
    }
    body.push(blank());
    if let Some(f) = all.get(look.index) {
        let color = if f.trigger == "manual" { t.dim } else { t.yellow };
        body.push(row(vec![ink(format!("when: {}", f.trigger), color)]));
        if f.steps.is_empty() {
            let text: Vec<&str> = f.body.lines().filter(|l| !l.trim().is_empty()).take(6).collect();
            body.extend(paragraph(&text.join(" · "), inner, t.text));
        }
        for step in f.steps.iter().take(8) {
            let text = one_line(&step.text);
            let what = if step.shell {
                vec![ink("$ ", t.yellow), ink(text, t.text)]
            } else {
                vec![ink(format!("› {text}"), t.text).italic()]
            };
            body.push(row([vec![seg("  ")], what].concat()));
        }
        body.extend(paragraph(&f.path, inner, t.dim));
        body.push(blank());
        let mut buttons = vec![];
        if f.runs {
            buttons.extend([button(" ▶ run now ".into(), t.green, format!("flowrun:{}", look.index), t), seg("  ")]);
        }
        buttons.push(button(format!(" {} edit .md ", I.edit), t.yellow, format!("flowedit:{}", look.index), t));
        buttons.push(seg("  "));
        buttons.push(button(format!(" {} new ", I.plus), t.blue, "flownew".into(), t));
        body.push(row(buttons));
    }
    body.push(row(vec![ink("⏎ run · e edit · n new · $ = command, text = instruction for Claude", t.dim)]));
    look.boxed(&format!("{} flows", I.tools), body, wide)
}

pub fn notes(all: &[NoteRow], look: &Look) -> Vec<Row> {
    let (t, (wide, inner)) = (look.t, look.small());
    let items: Vec<_> = all.iter().map(|n| (one_line(&n.title), n.changed.clone())).collect();
    let mut body = list(&items, look.index, inner, look.height.saturating_sub(8).max(3), "notepick", t);
    if all.is_empty() {
        body.extend(paragraph("no notes yet · n creates the first one", inner, t.dim));
    }
    body.extend([blank(), row(hint(t, &[("n", "new"), ("⏎", "open"), ("esc", "close")]))]);
    look.boxed("notes", body, wide)
}
