//! The agents: the default first, then each `.md` file, and what the marked one is.
use super::{Look, key, mark, rule};
use crate::icons::I;
use crate::text::{Row, blank, fit, ink, left, one_line, right, row, seg, spread, width, wrap_with};
use crate::theme::Theme;
use crate::view::chrome::window;
use phx_engine::AgentFile;
use ratatui::style::Color;

fn effort(level: Option<&str>, t: &Theme) -> (String, Color) {
    match level {
        None => ("—".into(), t.dim),
        Some(e @ "low") => (format!("◔ {e}"), t.green),
        Some(e @ "medium") => (format!("◑ {e}"), t.yellow),
        Some(e @ "high") => (format!("◕ {e}"), t.accent),
        Some(e) => (format!("● {e}"), t.accent),
    }
}

pub fn rows(look: &Look) -> Vec<Row> {
    let (t, (wide, inner), index) = (look.t, look.large(), look.index);
    let default = AgentFile {
        id: String::new(),
        name: "Default".into(),
        description: "Phoenix A's concise and economical style".into(),
        model: None,
        effort: None,
        prompt: String::new(),
        path: String::new(),
        project: false,
    };
    let all: Vec<&AgentFile> = std::iter::once(&default).chain(look.agents).collect();
    let used = &look.state.app.agent.id;
    let names = (all.iter().map(|a| width(&a.name)).max().unwrap_or(0).max(8) + 2).min(20);
    let (efforts, tags) = (10, 9);
    let details = inner.saturating_sub(4 + names + efforts + tags).max(10);

    let max = look.height.saturating_sub(22).max(3);
    let shown = window(index, all.len(), max);
    let mut body = vec![blank()];
    if shown.start > 0 {
        body.push(row(vec![ink(format!("    ↑ {} more", shown.start), t.dim)]));
    }
    let below = all.len() - shown.end;
    for i in shown {
        let a = all[i];
        let (on, active) = (i == index, a.id == *used);
        let bg = on.then_some(t.selected);
        let lit = on || active;
        let (level, tone) = effort(a.effort.as_deref(), t);
        let origin = if i == 0 {
            "built-in"
        } else if a.project {
            "project"
        } else {
            "global"
        };
        let mut segs = vec![
            mark(on, t),
            ink(if active { "● " } else { "  " }, t.green),
            ink(left(&one_line(&a.name), names), if lit { t.white } else { t.text }).bold_if(lit),
        ];
        segs.extend(fit(vec![ink(one_line(&a.description), t.dim)], details - 1, bg));
        segs.push(ink(format!(" {}", left(&level, efforts)), tone));
        segs.push(ink(right(origin, tags - 1), if a.project { t.blue } else { t.dim }));
        body.push(row(segs).bg(bg).action(format!("agentpick:{i}")));
    }
    if below > 0 {
        body.push(row(vec![ink(format!("    ↓ {below} more"), t.dim)]));
    }
    body.extend([blank(), rule(inner, t)]);

    let a = all.get(index).copied().unwrap_or(&default);
    let own = !a.id.is_empty();
    let mut title = vec![ink("▍", t.accent), ink(one_line(&a.name), t.white).bold()];
    if a.id == *used {
        title.push(ink("  ● in use", t.green));
    }
    body.push(row(title));
    body.extend(wrap_with(&[ink(one_line(&a.description), t.text)], inner, &[seg("  ")], &[seg("  ")]));
    let (level, tone) = effort(a.effort.as_deref(), t);
    let level = if a.effort.is_some() { level } else { "current".into() };
    let scope = if !own {
        "built-in"
    } else if a.project {
        "this project"
    } else {
        "every project"
    };
    body.extend([
        blank(),
        row(vec![
            ink("  effort ", t.dim),
            ink(level, tone),
            ink("    model ", t.dim),
            ink(a.model.as_deref().unwrap_or("current"), if a.model.is_some() { t.white } else { t.dim }),
            ink("    scope ", t.dim),
            ink(scope, if a.project { t.blue } else { t.text }),
        ]),
    ]);
    if own {
        body.push(row(vec![ink("  file   ", t.dim), ink(&a.path, t.text)]));
        let mut start = a.prompt.lines().map(one_line).filter(|l| !l.is_empty()).take(3).peekable();
        if start.peek().is_some() {
            body.push(blank());
        }
        body.extend(start.map(|l| row(vec![ink("  │ ", t.line), ink(l, t.dim)])));
    } else {
        body.push(row(vec![
            ink("  no file: ", t.dim),
            ink("n", t.white).bold(),
            ink(" creates an agent of your own", t.dim),
        ]));
    }
    let mut keys = key("⏎", "use", t.green, format!("agentpick:{index}"), t).to_vec();
    if own {
        keys.extend(key("e", "edit .md", t.yellow, format!("agentedit:{index}"), t));
    }
    keys.extend(key("n", "new", t.blue, "agentnew".into(), t));
    body.extend([blank(), rule(inner, t), row(spread(keys, vec![ink("↑↓ choose · esc close", t.dim)], inner, None))]);
    look.boxed(&format!("{} agents", I.agent), body, wide)
}
