//! Each call: what was asked, who answered, what it cost and how it ended. The texts are masked, whatever `/filter` says, and
//! cut: this says what happened, it is not a copy of the conversation.
use phx_base::{format, jsonl, paths, text};
use phx_domain::redact::redact;
use phx_models::helper::{self, Used};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const KEPT: usize = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    #[default]
    Tab,
    /// The orchestrator's helpers.
    Mcp,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Call {
    pub at: String,
    pub origin: Origin,
    pub project: String,
    pub model: String,
    pub provider: String,
    pub prompt: String,
    /// The start of the answer, or the error.
    pub answer: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cache_read: u64,
    pub cost_usd: Option<f64>,
    pub duration_ms: u64,
    pub ok: bool,
    /// How many tools the answer used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<u64>,
}

pub fn file() -> PathBuf {
    paths::state().join("trace.jsonl")
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() > max { format!("{}…", text::head(s, max - 1)) } else { s.into() }
}

/// Adds a call of a tab, made in `cwd`.
pub fn record(file: &Path, call: Call, cwd: &Path) {
    let clean = |s: &str| cut(&redact(&one_line(s), cwd, false).text, KEPT);
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let call = Call { at, origin: Origin::Tab, prompt: clean(&call.prompt), answer: clean(&call.answer), ..call };
    // A turn never fails because of its trace.
    let _ = jsonl::append(file, &call);
}

/// Lines from before the request was kept have nothing to show.
fn of_helper(u: Used) -> Option<Call> {
    let paid = u.key == "paid";
    let ok = u.status == 200;
    Some(Call {
        prompt: one_line(&u.request?),
        at: u.at,
        origin: Origin::Mcp,
        project: String::new(),
        model: u.model.unwrap_or_else(|| "deepseek".into()),
        provider: if paid { "deepseek" } else { "free" }.into(),
        answer: if ok { String::new() } else { format!("HTTP error {}", u.status) },
        tokens_in: u.tokens_in,
        tokens_out: u.tokens_out,
        cache_read: u.cache_read,
        cost_usd: Some(u.cost.filter(|_| paid).unwrap_or(0.0)),
        duration_ms: u.ms.unwrap_or(0),
        ok,
        tools: None,
    })
}

fn last_of(tabs: Vec<Call>, helpers: Vec<Used>, limit: usize) -> Vec<Call> {
    let mut all: Vec<Call> = tabs.into_iter().chain(helpers.into_iter().filter_map(of_helper)).collect();
    all.sort_by(|a, b| b.at.cmp(&a.at));
    all.truncate(limit);
    all
}

/// The last calls of this computer, the newest first.
pub fn last(limit: usize) -> Vec<Call> {
    last_of(jsonl::read(&file()), jsonl::read(&helper::usage_file()), limit)
}

/// The message of `/trace`.
pub fn report(calls: &[Call], limit: usize) -> String {
    if calls.is_empty() {
        return "**Trace**\n\nNo calls recorded yet: the trace counts from this version on.".into();
    }
    let cost = |v: Option<f64>| match v {
        None => "plan".into(),
        Some(0.0) => "free".into(),
        Some(v) => format::money(v),
    };
    let cell = |s: &str, max: usize| match cut(&one_line(&s.replace('|', "\\|")), max) {
        s if s.is_empty() => "–".into(),
        s => s,
    };
    let n = calls.len();
    let s = if n == 1 { "" } else { "s" };
    let mut out = format!(
        "**Trace · last {n} call{s}**\n\n| when | origin | model | tokens | cost | time | result | request |\n|---|---|---|---:|---:|---:|---|---|\n"
    );
    for c in calls {
        let when = crate::when(&c.at).map(|d| format!("{} {}", format::day_month(&d), format::clock(&d)));
        let origin = if c.origin == Origin::Mcp { "MCP" } else { &c.project };
        let time = if c.duration_ms > 0 { format!("{:.1} s", c.duration_ms as f64 / 1000.0) } else { "–".into() };
        let result = match (c.ok, c.tools.unwrap_or(0)) {
            (false, _) => format!("✗ {}", cell(&c.answer, 40)),
            (true, 0) => "✓".into(),
            (true, tools) => format!("✓ {tools} tools"),
        };
        out += &format!(
            "| {} | {} | {} | {} | {} | {time} | {result} | {} |\n",
            when.unwrap_or_default(),
            cell(origin, 18),
            cell(&c.model, 24),
            format::compact(c.tokens_in + c.tokens_out + c.cache_read),
            cost(c.cost_usd),
            cell(&c.prompt, 70)
        );
    }
    let failed = calls.iter().filter(|c| !c.ok).count();
    let paid = calls.iter().filter_map(|c| c.cost_usd).sum();
    out + &format!(
        "\n{n} calls · {failed} with errors · {} paid outside the plan. Requests masked (LGPD) and cut at {KEPT} characters. More: /trace {}.",
        cost(Some(paid)),
        (limit * 2).min(100)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_masked_and_cut() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("t.jsonl");
        let call = Call { prompt: format!("mail  a@b.com {}", "x".repeat(400)), tools: Some(2), ..Call::default() };
        record(&file, call, dir.path());
        let calls: Vec<Call> = jsonl::read(&file);
        assert!(calls[0].prompt.starts_with("mail ‹EMAIL› xxx") && calls[0].prompt.chars().count() == KEPT);
    }

    #[test]
    fn both_sources_the_newest_first() {
        let tab = |at: &str| Call { at: at.into(), project: "a|b".into(), ok: true, ..Call::default() };
        let helper = |at: &str, request: Option<&str>, status| Used {
            at: at.into(),
            key: "paid".into(),
            cost: Some(0.02),
            status,
            request: request.map(Into::into),
            ..Used::default()
        };
        let at = |h: u32| format!("2026-12-20T{h:02}:00:00Z");
        let helpers = vec![helper(&at(2), Some("do"), 500), helper(&at(5), None, 200)];
        let calls = last_of(vec![tab(&at(1)), tab(&at(3)), tab(&at(0))], helpers, 3);
        assert_eq!(calls.iter().map(|c| c.at.clone()).collect::<Vec<_>>(), [at(3), at(2), at(1)]);
        let text = report(&calls, 3);
        assert!(text.contains("| a\\|b |") && text.contains("✗ HTTP error 500") && text.contains("$0.02"), "{text}");
        assert!(text.ends_with("More: /trace 6.") && report(&[], 3).contains("No calls"));
    }
}
