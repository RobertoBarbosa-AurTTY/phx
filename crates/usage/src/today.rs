//! Today's requests of every AI, in order, with where each one worked.
use crate::{Row, when};
use chrono::{DateTime, Local};
use phx_base::{format, jsonl};
use phx_models::delegate::{self, Event, What};
use phx_models::helper::{self, Used};
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub at: String,
    pub ai: String,
    #[serde(rename = "where")]
    pub place: String,
    pub ms: u64,
    pub tokens: u64,
    pub ok: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OfAi {
    pub ai: String,
    pub requests: u64,
    pub tokens: u64,
    pub first: String,
    pub last: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Today {
    pub day: String,
    pub lines: Vec<Line>,
    pub summary: Vec<OfAi>,
}

/// `File: src/jobs/x/tickets.ts. Change…` → `x/tickets.ts`.
fn file_in(request: &str) -> Option<String> {
    static FILE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[\w.‹›-]*(?:/[\w.‹›-]+)*\.[a-z]{1,5}\b").expect("a constant pattern"));
    let found = FILE.find(request)?.as_str();
    let parts: Vec<&str> = found.rsplit('/').take(2).collect();
    Some(parts.into_iter().rev().collect::<Vec<_>>().join("/"))
}

fn build(rows: &[Row], helpers: &[Used], events: &[Event], now: DateTime<Local>) -> Today {
    let day = format::day(&now);
    let today = |at: &str| when(at).is_some_and(|d| format::day(&d) == day);
    let of_tab = |r: &Row| {
        let name = match r.provider.as_str() {
            "claude" => "Claude",
            "deepseek" => "DeepSeek",
            "free" => "Free",
            "copilot" => "Copilot",
            "grok" => "Grok",
            other => other,
        };
        let model = r.model.trim_start_matches("deepseek-");
        let ai = if r.model.is_empty() || r.model == r.provider { name.into() } else { format!("{name} {model}") };
        let place = format!("tab {}", r.project);
        Line { at: r.at.clone(), ai, place, ms: r.duration_ms, tokens: r.tokens(), ok: r.ok }
    };
    let of_helper = |u: &Used| {
        let ai = match u.key.as_str() {
            "paid" => format!("DeepSeek {}", u.model.as_deref().unwrap_or_default().trim_start_matches("deepseek-")),
            key => format!("Free {key}"),
        };
        let made = |e: &&Event| e.event == What::Created && Some(&e.id) == u.id.as_ref();
        let project = events.iter().find(made).and_then(|e| e.project.clone());
        let place: Vec<String> = project.into_iter().chain(u.request.as_deref().and_then(file_in)).collect();
        Line {
            at: u.at.clone(),
            ai: format!("{} (MCP)", ai.trim()),
            place: if place.is_empty() { "MCP".into() } else { place.join(" · ") },
            ms: u.ms.unwrap_or(0),
            tokens: u.tokens_in + u.tokens_out + u.cache_read,
            // Older lines have no status.
            ok: matches!(u.status, 0 | 200),
        }
    };
    let tabs = rows.iter().filter(|r| today(&r.at)).map(of_tab);
    let mut lines: Vec<Line> = tabs.chain(helpers.iter().filter(|u| today(&u.at)).map(of_helper)).collect();
    lines.sort_by_cached_key(|l| when(&l.at));
    let mut summary: Vec<OfAi> = vec![];
    for l in &lines {
        let ai = l.ai.split(' ').next().unwrap_or_default();
        match summary.iter_mut().find(|s| s.ai == ai) {
            Some(s) => (s.requests, s.tokens, s.last) = (s.requests + 1, s.tokens + l.tokens, l.at.clone()),
            None => summary.push(OfAi {
                ai: ai.into(),
                requests: 1,
                tokens: l.tokens,
                first: l.at.clone(),
                last: l.at.clone(),
            }),
        }
    }
    Today { day, lines, summary }
}

pub fn read() -> Today {
    let helpers: Vec<Used> = jsonl::read(&helper::usage_file());
    build(&crate::read(&crate::file()), &helpers, &jsonl::read(&delegate::events_file()), Local::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{noon, row};

    #[test]
    fn who_worked_where() {
        let at = |h: i64| (noon() - chrono::Duration::hours(h)).to_rfc3339();
        let paid = Used {
            at: at(1),
            key: "paid".into(),
            model: Some("deepseek-flash".into()),
            id: Some("x".into()),
            status: 500,
            request: Some("File: src/jobs/a/b.ts. Change".into()),
            ..Used::default()
        };
        let free = Used { at: at(3), key: "A".into(), ..Used::default() };
        let made = Event { id: "x".into(), project: Some("shop".into()), ..Event::default() };
        let t = build(
            &[row("deepseek", "deepseek-v4", 2, None), row("claude", "claude", 48, None)],
            &[paid, free],
            &[made],
            noon(),
        );
        let seen: Vec<_> = t.lines.iter().map(|l| (l.ai.as_str(), l.place.as_str(), l.ok)).collect();
        assert_eq!(
            seen,
            [
                ("Free A (MCP)", "MCP", true),
                ("DeepSeek v4", "tab shop", true),
                ("DeepSeek flash (MCP)", "shop · a/b.ts", false)
            ]
        );
        assert_eq!(
            t.summary.iter().map(|s| (s.ai.as_str(), s.requests)).collect::<Vec<_>>(),
            [("Free", 1), ("DeepSeek", 2)]
        );
    }
}
