//! The agents at work: their block in the chat, and the bar above the message box.
use super::chat::Options;
use crate::icons::I;
use crate::text::{Row, fit, ink, one_line, row, sanitize, seg, spread, wrap_with};
use crate::theme::Theme;
use phx_base::format::{elapsed, local};
use phx_domain::session::AgentEnd;
use phx_domain::state::{AgentRun, Block, RunStatus, TeamBlock};
use std::sync::Arc;

fn plural(n: impl Into<u64>, what: &str) -> String {
    let n = n.into();
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// What it is doing, or how it ended.
fn doing(a: &AgentRun, now: i64) -> String {
    let last = a.log.last().map(|l| l.text.as_str());
    let ended = |word: &str| {
        let report = a.report.as_deref().and_then(|r| r.lines().find(|l| !l.trim().is_empty()));
        report.unwrap_or(word).to_string()
    };
    one_line(&match a.status {
        RunStatus::Running if a.quiet(now) => {
            let last = last.map(|l| format!(" · last: {l}")).unwrap_or_default();
            format!("no new action for {}{last}", elapsed(now - a.last_at))
        }
        RunStatus::Running => last.unwrap_or("starting…").into(),
        RunStatus::Ended(AgentEnd::Ok) => ended("done"),
        RunStatus::Ended(AgentEnd::Error) => ended("failed"),
        RunStatus::Ended(AgentEnd::Stopped) => ended("stopped"),
    })
}

pub fn rows(b: &TeamBlock, cols: usize, o: &Options) -> Vec<Row> {
    let (t, now) = (o.t, o.now);
    let count = |is: &dyn Fn(&AgentRun) -> bool| b.agents.iter().filter(|a| is(a)).count();
    let ended = |end: AgentEnd| count(&|a| a.status == RunStatus::Ended(end));
    let quiet = count(&|a| a.quiet(now));
    let totals = [
        (count(&|a| a.status == RunStatus::Running) - quiet, "running", t.accent),
        (quiet, "quiet", t.yellow),
        (ended(AgentEnd::Ok), "done", t.green),
        (ended(AgentEnd::Error), "failed", t.red),
        (ended(AgentEnd::Stopped), "stopped", t.dim),
    ];
    let mut right = vec![];
    for (n, label, color) in totals.into_iter().filter(|(n, ..)| *n > 0) {
        if !right.is_empty() {
            right.push(ink(" · ", t.dim));
        }
        right.push(ink(format!("{n} {label}"), color));
    }
    right.push(seg(" "));
    let agents = plural(b.agents.len() as u64, "agent");
    let title =
        vec![ink(format!(" {} ", I.agent), t.accent), ink("Team", t.white).bold(), ink(format!("  {agents}"), t.dim)];
    let mut rows = vec![row(spread(title, right, cols, t.tool_bg)).bg(t.tool_bg)];
    for a in &b.agents {
        let action = format!("group:agent:{}", a.id);
        let open = o.expanded.contains(&action);
        let bg = if o.selected == Some(action.as_str()) { t.selected } else { t.tool_bg };
        let (icon, color) = match a.status {
            _ if a.quiet(now) => (I.alert, t.yellow),
            RunStatus::Running => (o.spinner, t.accent),
            RunStatus::Ended(AgentEnd::Ok) => (I.done, t.green),
            RunStatus::Ended(AgentEnd::Error) => (I.error, t.red),
            RunStatus::Ended(AgentEnd::Stopped) => ("–", t.dim),
        };
        let left = vec![
            ink(if open { " ▾ " } else { " ▸ " }, t.purple),
            ink(format!("{icon} "), color),
            ink(one_line(&a.name), t.white).bold(),
            ink(format!("  {}", one_line(&a.task)), t.text),
        ];
        let took = elapsed(a.ended_at.unwrap_or(now) - a.started_at);
        let right = vec![ink(format!("{} · {took} ", plural(a.actions, "action")), t.dim)];
        let state = if matches!(color, c if c == t.yellow || c == t.red) { color } else { t.dim };
        rows.push(row(spread(left, right, cols, bg)).bg(bg).action(action.as_str()));
        rows.push(row(fit(vec![seg("     "), ink(doing(a, now), state)], cols, bg)).bg(bg).action(action.as_str()));
        if !open {
            continue;
        }
        for l in &a.log {
            let at = local(l.at);
            let line = vec![ink(format!("     {}  ", at.format("%H:%M:%S")), t.dim), ink(one_line(&l.text), t.text)];
            rows.push(row(fit(line, cols, t.code_bg)).bg(t.code_bg).action(action.as_str()));
        }
        if let Some(report) = &a.report {
            let text = [ink(sanitize(report).trim(), t.text)];
            let lines = wrap_with(&text, cols, &[seg("     ")], &[seg("     ")]);
            rows.extend(lines.into_iter().map(|r| r.bg(t.code_bg).action(action.as_str())));
        }
    }
    rows
}

/// One line while agents work, whatever part of the chat is on screen; a click goes to them.
pub fn bar(blocks: &[Arc<Block>], cols: usize, t: &Theme, spinner: &str, now: i64) -> Option<Row> {
    let teams = blocks.iter().filter_map(|b| if let Block::Team(team) = &**b { Some(team) } else { None });
    let mut running: Vec<&AgentRun> =
        teams.flat_map(|t| &t.agents).filter(|a| a.status == RunStatus::Running).collect();
    // The one that may need a look comes first.
    running.sort_by_key(|a| (!a.quiet(now), -a.last_at));
    let first = running.first()?;
    let count = plural(running.len() as u64, "agent");
    let mut left = vec![ink(format!("  {spinner} "), t.accent), ink(format!("{count} working"), t.white).bold()];
    for a in &running {
        let color = if a.quiet(now) { t.yellow } else { t.dim };
        left.push(ink(format!("  ·  {}: {}", one_line(&a.name), doing(a, now)), color));
    }
    let right = vec![ink("esc twice stops  ", t.dim), ink("see ↑  ", t.accent)];
    Some(row(spread(left, right, cols, t.tool_bg)).bg(t.tool_bg).action(format!("seeteam:{}", first.id)))
}
