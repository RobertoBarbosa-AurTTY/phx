//! The model of the tab: one row for each, by who serves it, and what the marked one is.
use super::{Look, key, rule};
use crate::icons::I;
use crate::text::{Row, Seg, blank, fit, ink, left, right, row, seg, spread, width, width_of, wrap_with};
use crate::theme::Theme;
use phx_domain::model;
use phx_models::choices::{ECONOMY_AT, Group};
use ratatui::style::Color;

fn color(g: Group, t: &Theme) -> Color {
    match g {
        Group::Claude => t.accent,
        Group::Grok => t.white,
        Group::DeepSeek => t.blue,
        Group::Free => t.green,
    }
}

/// Its name, its cost, and what is said beside it.
fn group(g: Group) -> (&'static str, &'static str, &'static str) {
    match g {
        Group::Claude => ("CLAUDE", "plan", "Claude plan · no extra cost"),
        Group::Grok => ("GROK", "grok plan", "Grok plan · its own weekly quota"),
        Group::DeepSeek => ("DEEPSEEK", "$ paid", "DeepSeek API · paid per use"),
        Group::Free => ("FREE", "free", "SandBase free keys"),
    }
}

/// What it is, and which model answers.
fn about(id: &str) -> Option<(&'static str, &'static str)> {
    Some(match id {
        "orchestrator" => (
            "Claude Sonnet. Below 70% of the weekly plan it is plain Claude; from 70% on it hands reading, summaries and extraction to DeepSeek, so the week lasts longer.",
            "Claude Sonnet",
        ),
        "orchestrator-opus" => (
            "DeepClaude on Opus: architecture and hard tasks. Same 70% economy rule; uses more of the plan per message.",
            "Claude Opus",
        ),
        "sonnet" => ("Plain Claude Sonnet, never routed to DeepSeek. Good balance for everyday work.", "Claude Sonnet"),
        "opus" => ("Plain Claude Opus, the most capable. Spends the plan fastest.", "Claude Opus"),
        "haiku" => ("Claude Haiku: quick answers and small edits, light on the plan.", "Claude Haiku"),
        "grok" => (
            "Grok 4.7 through `grok agent` (ACP). Uses the Grok plan, not Claude's; its conversations are its own, so switching from Claude starts a new one.",
            "Grok 4.7",
        ),
        "grok:grok-4.7-build-fast" => (
            "Grok's fast build model: quick edits and questions, lighter on the Grok weekly quota.",
            "grok-4.7-build-fast",
        ),
        "deepclaude-pro" => (
            "DeepSeek V4 Pro running inside Claude Code. Billed by the DeepSeek API per token; does not touch the Claude plan.",
            "DeepSeek V4 Pro",
        ),
        "deepclaude-flash" => (
            "DeepSeek Flash inside Claude Code: cheap and fast, billed per token by the DeepSeek API.",
            "DeepSeek Flash",
        ),
        "free" => (
            "DeepSeek V4.1 Flash through SandBase. Key A serves the first 200 requests of the day, then key B (when saved) takes over: 400 in all. No subagents.",
            "DeepSeek V4.1 Flash",
        ),
        _ => return None,
    })
}

pub fn rows(look: &Look) -> Vec<Row> {
    let (t, (wide, inner)) = (look.t, look.large());
    let (all, current, index) = (&look.state.app.models, &look.state.tab.model, look.index);
    let economy = look.state.app.economy;
    let names = all.iter().map(|m| width(m.label)).max().unwrap_or(0) + 2;
    let costs = 11;
    let details = inner.saturating_sub(5 + names + costs).max(10);
    let name = |label: &str, on: bool, used: bool| {
        let lit = on || used;
        [
            ink(if on { " ▸ " } else { "   " }, t.accent).bold(),
            ink(if used { "● " } else { "  " }, t.green),
            ink(left(label, names), if lit { t.white } else { t.text }).bold_if(lit),
        ]
    };

    let mut body = vec![blank()];
    let mut last = None;
    for (i, m) in all.iter().enumerate() {
        let (title, cost, note) = group(m.group);
        if last != Some(m.group) {
            if last.is_some() {
                body.push(blank());
            }
            last = Some(m.group);
            let state = m.unavailable.map_or(ink("● ready", t.green), |why| ink(format!("✗ {why}"), t.yellow));
            let mut segs = vec![
                ink(" ▌", color(m.group, t)),
                ink(title, color(m.group, t)).bold(),
                ink(format!("  {note}"), t.dim),
            ];
            let line = inner.saturating_sub(width_of(&segs) + width(&state.text) + 3);
            segs.extend([ink(format!(" {} ", "─".repeat(line)), t.line), state]);
            body.push(row(segs));
        }
        let on = i == index;
        let bg = on.then_some(t.selected);
        let saves = economy && model::is_orchestrator(m.id);
        let mut segs = name(m.label, on, m.id == current).to_vec();
        segs.extend(fit(vec![ink(m.detail, if on { t.text } else { t.dim })], details - 1, bg));
        let (cost, tone) = if saves { ("economy", t.green) } else { (cost, color(m.group, t)) };
        segs.push(ink(format!(" {}", right(cost, costs - 1)), tone));
        body.push(row(segs).bg(bg).action(format!("modelpick:{i}")));
    }
    let known = all.iter().any(|m| m.id == current);
    let on = index == all.len();
    let mut segs = name("other…", on, !known).to_vec();
    segs.push(ink(
        if known { "type any model name (e.g. claude-opus-5-6)".into() } else { format!("in use: {current}") },
        t.dim,
    ));
    body.extend([
        blank(),
        row(segs).bg(on.then_some(t.selected)).action(format!("modelpick:{}", all.len())),
        blank(),
        rule(inner, t),
    ]);

    let title = |bar: Color, name: &str| vec![ink("▍", bar), ink(name, t.white).bold()];
    match all.get(index) {
        Some(m) => {
            let (text, runs) = about(m.id).unwrap_or((m.detail, m.label));
            let tone = color(m.group, t);
            let mut head = title(tone, m.label);
            if m.id == current {
                head.push(ink("  ● in use", t.green));
            }
            body.push(row(head));
            body.extend(wrap_with(&[ink(text, t.text)], inner, &[seg("  ")], &[seg("  ")]));
            body.push(blank());
            let fact = |label: &str, value: String, color| [ink(label, t.dim), ink(value, color), seg("    ")];
            let mut facts: Vec<Seg> = vec![seg("  ")];
            facts.extend(fact("runs ", runs.into(), t.white));
            facts.extend(fact("cost ", group(m.group).1.into(), tone));
            if model::is_orchestrator(m.id) {
                let week = look
                    .state
                    .app
                    .limits
                    .as_ref()
                    .and_then(|l| l.week)
                    .map_or("—".into(), |w| format!("{:.0}%", w * 100.0));
                facts.extend(if economy {
                    fact("economy ", format!("on · week {week}"), t.green)
                } else {
                    fact("economy ", format!("off · week {week} of {:.0}%", ECONOMY_AT * 100.0), t.dim)
                });
            }
            body.push(row(facts));
            body.extend(m.unavailable.map(|why| row(vec![ink(format!("  ✗ {why}"), t.yellow)])));
        }
        None => {
            body.push(row(title(t.accent, "Other model")));
            let text = "Any name claude accepts, a DeepSeek id or free:<sandbase model> (e.g. free:z-ai/glm-5.3).";
            body.extend(wrap_with(&[ink(text, t.text)], inner, &[seg("  ")], &[seg("  ")]));
        }
    }
    let keys = key("⏎", "use on this tab", t.green, format!("modelpick:{index}"), t).to_vec();
    let help = vec![ink("↑↓ choose · esc close · applies from the next message", t.dim)];
    body.extend([blank(), rule(inner, t), row(spread(keys, help, inner, None))]);
    look.boxed(&format!("{} model for this tab", I.gauge), body, wide)
}
