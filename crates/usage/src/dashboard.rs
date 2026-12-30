//! What each model used today, and how much it saved to hand work to DeepSeek: its tokens at the price of Claude Opus, less
//! what was really paid. Claude is paid by the plan; its price is there only to compare.
use crate::delegations::{self, Summary};
use crate::{Row, start_of_day, when};
use chrono::{DateTime, Local, Utc};
use phx_base::{format, jsonl};
use phx_models::delegate::{self, Event};
use phx_models::free::{KEY_LIMIT, Quota, resets_at};
use phx_models::helper::{self, Used};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Cap {
    pub used: u64,
    pub limit: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub label: &'static str,
    /// Answers of the tabs and calls of the helpers.
    pub calls: u64,
    pub tokens: u64,
    /// USD; `None` for the plan.
    pub paid: Option<f64>,
    /// The same tokens at the price of the Claude API.
    pub claude_equiv: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota: Option<Cap>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Delegations {
    pub today: Summary,
    /// One day is too small a sample.
    pub last30_days: Summary,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    pub day: String,
    /// Claude, DeepSeek, free A, free B.
    pub lines: [Line; 4],
    pub paid_usd: f64,
    pub saved_usd: f64,
    pub free_reset: String,
    pub delegations: Delegations,
}

/// USD of the Claude API. An unknown model is priced as Opus, which would do the work.
fn claude_price(model: &str, input: u64, output: u64, cached: u64) -> f64 {
    let (i, o, c) = match model.to_lowercase() {
        m if m.contains("sonnet") => (2.0, 10.0, 0.1),
        m if m.contains("haiku") => (0.1, 0.5, 0.01),
        _ => (4.0, 20.0, 0.2),
    };
    (input as f64 * i + output as f64 * o + cached as f64 * c) / 1e6
}

/// `free_tabs`: what the tabs used of the free model in the UTC day.
fn build(rows: &[Row], helpers: &[Used], events: &[Event], free_tabs: u64, now: DateTime<Local>) -> Dashboard {
    let day = format::day(&now);
    let utc = format::day(&now.with_timezone(&Utc));
    let today = |at: &str| when(at).is_some_and(|d| format::day(&d) == day);
    let line = |label, paid| Line { label, paid, ..Line::default() };
    let mut lines = [
        line("Claude (plan)", None),
        line("DeepSeek paid", Some(0.0)),
        line("Free A", Some(0.0)),
        line("Free B", Some(0.0)),
    ];
    let mut add = |at: usize, tokens: (u64, u64, u64), model: &str, cost: Option<f64>| {
        let l = &mut lines[at];
        l.calls += 1;
        l.tokens += tokens.0 + tokens.1 + tokens.2;
        l.claude_equiv += claude_price(model, tokens.0, tokens.1, tokens.2);
        l.paid = l.paid.map(|p| p + cost.unwrap_or(0.0));
    };
    for r in rows.iter().filter(|r| today(&r.at)) {
        let tokens = (r.tokens_in, r.tokens_out, r.cache_read);
        match r.provider.as_str() {
            "claude" => add(0, tokens, &r.model, None),
            "deepseek" => add(1, tokens, "opus", r.cost_usd),
            "free" => add(2, tokens, "opus", None),
            _ => {}
        }
    }
    for u in helpers.iter().filter(|u| today(&u.at)) {
        let tokens = (u.tokens_in, u.tokens_out, u.cache_read);
        match u.key.as_str() {
            "paid" => add(1, tokens, "opus", u.cost),
            "A" => add(2, tokens, "opus", None),
            "B" => add(3, tokens, "opus", None),
            _ => {}
        }
    }
    let limit = u64::from(KEY_LIMIT);
    // The tabs spend key A first.
    let tabs_a = free_tabs.min(limit);
    let calls = |key: &str| helpers.iter().filter(|u| u.key == key && u.at.starts_with(&utc)).count() as u64;
    lines[2].quota = Some(Cap { used: tabs_a + calls("A"), limit });
    lines[3].quota = Some(Cap { used: free_tabs - tabs_a + calls("B"), limit });
    let paid_usd = lines[1].paid.unwrap_or(0.0);
    let saved_usd = lines[1..].iter().map(|l| l.claude_equiv).sum::<f64>() - paid_usd;
    let since = |days| delegations::summarize(events, start_of_day(now, days));
    let delegations = Delegations { today: since(0), last30_days: since(29) };
    Dashboard { day, lines, paid_usd, saved_usd, free_reset: resets_at(), delegations }
}

pub fn read() -> Dashboard {
    let helpers: Vec<Used> = jsonl::read(&helper::usage_file());
    let events: Vec<Event> = jsonl::read(&delegate::events_file());
    build(&crate::read(&crate::file()), &helpers, &events, Quota::default().used().into(), Local::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{noon, row};

    #[test]
    fn what_was_paid_what_was_saved_and_the_quota() {
        let used = |key: &str, cost| Used {
            at: noon().with_timezone(&Utc).to_rfc3339(),
            key: key.into(),
            tokens_in: 1_000_000,
            cost,
            ..Used::default()
        };
        let rows = [
            row("claude", "sonnet", 0, None),
            row("deepseek", "x", 0, Some(0.5)),
            row("free", "free", 48, None),
            row("grok", "grok", 0, None),
        ];
        let d = build(&rows, &[used("paid", Some(1.0)), used("A", None), used("B", None)], &[], 250, noon());
        assert_eq!(d.lines.iter().map(|l| l.calls).collect::<Vec<_>>(), [1, 2, 1, 1]);
        assert_eq!((d.paid_usd, d.lines[0].paid), (1.5, None));
        // Three helper calls of a million tokens at Opus, and the small answer of the tab.
        assert!((d.saved_usd - (12.0 + 0.0008 - 1.5)).abs() < 1e-9, "{}", d.saved_usd);
        assert_eq!(
            (d.lines[2].quota.clone(), d.lines[3].quota.clone()),
            (Some(Cap { used: 201, limit: 200 }), Some(Cap { used: 51, limit: 200 }))
        );
    }

    #[test]
    fn nothing_at_all() {
        let d = build(&[], &[], &[], 0, noon());
        assert!(d.lines.iter().all(|l| l.calls == 0) && d.saved_usd == 0.0);
    }
}
