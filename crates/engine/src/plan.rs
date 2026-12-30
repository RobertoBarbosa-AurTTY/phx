//! How much of the Claude plan is used, read from Claude Code's `/usage` report.
use anyhow::{Context, bail};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone};
use phx_base::{shell, text};
use phx_domain::session::PlanLimits;
use regex::Regex;
use serde_json::Value;
use std::process::Stdio;
use std::sync::LazyLock;

/// Its percentages and reset times; `None` when the text is not such a report.
pub fn read_report(text: &str, now: DateTime<Local>) -> Option<PlanLimits> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^\s*Current (session|week \(all models\)):\s*(\d{1,3}(?:\.\d+)?)%\s+used\b(.*)$")
            .expect("a constant pattern")
    });
    let mut out = PlanLimits { at: now.timestamp_millis(), ..PlanLimits::default() };
    for m in LINE.captures_iter(text) {
        let used = m[2].parse::<f64>().ok().map(|n| n / 100.0);
        let resets = reset_time(&m[3], now);
        if m[1].eq_ignore_ascii_case("session") {
            (out.session, out.session_resets) = (used, resets);
        } else {
            (out.week, out.week_resets) = (used, resets);
        }
    }
    (out.session.is_some() || out.week.is_some()).then_some(out)
}

/// `… resets Dec 19, 6:20pm (America/Maceio)`, in epoch seconds: the report is written in this computer's zone.
fn reset_time(rest: &str, now: DateTime<Local>) -> Option<i64> {
    static WHEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)resets\s+([a-z]{3})[a-z]*\s+(\d{1,2})(?:,\s*(\d{4}))?,?\s+(\d{1,2})(?::(\d{2}))?\s*(am|pm)")
            .expect("a constant pattern")
    });
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let m = WHEN.captures(rest)?;
    let month = MONTHS.iter().position(|name| m[1].eq_ignore_ascii_case(name))? as u32 + 1;
    let number = |i: usize| m.get(i).and_then(|n| n.as_str().parse::<u32>().ok());
    let hour = number(4)? % 12 + if m[6].eq_ignore_ascii_case("pm") { 12 } else { 0 };
    let on = |year: i32| {
        let at = NaiveDate::from_ymd_opt(year, month, number(2)?)?.and_hms_opt(hour, number(5).unwrap_or(0), 0)?;
        Local.from_local_datetime(&at).earliest()
    };
    let at = match number(3) {
        Some(year) => on(year as i32)?,
        // The year is not always given: well in the past, it is next year's.
        None => on(now.year()).filter(|at| *at >= now - Duration::days(2)).or_else(|| on(now.year() + 1))?,
    };
    Some(at.timestamp())
}

/// The limits after a report. A reset time it does not give stays, unless it passed: it would zero the new numbers.
pub fn after_report(before: Option<&PlanLimits>, report: &PlanLimits) -> PlanLimits {
    let old = before.cloned().unwrap_or_default();
    let kept = |fresh: Option<f64>, resets: Option<i64>, was: Option<i64>| {
        resets.or(was.filter(|at| fresh.is_none() || at * 1000 > report.at))
    };
    PlanLimits {
        session: report.session.or(old.session),
        week: report.week.or(old.week),
        session_resets: kept(report.session, report.session_resets, old.session_resets),
        week_resets: kept(report.week, report.week_resets, old.week_resets),
        at: report.at,
    }
}

/// The report, asked in a process of its own so that it never enters a conversation: a local command, with no model turn
/// and no cost.
pub async fn fetch_report() -> anyhow::Result<String> {
    let mut command = shell::command("claude");
    command.args(["-p", "/usage", "--output-format", "json", "--no-session-persistence", "--safe-mode", "--tools", ""]);
    command.current_dir(std::env::temp_dir()).stdin(Stdio::null());
    let ended = tokio::time::timeout(std::time::Duration::from_secs(30), command.output()).await;
    let out = ended.context("claude took too long to answer")?.context("could not run claude")?;
    let Ok(answer) = serde_json::from_slice::<Value>(&out.stdout) else {
        let errors = String::from_utf8_lossy(&out.stderr);
        let why = errors.lines().find(|l| !l.trim().is_empty()).unwrap_or("no answer");
        bail!("claude failed: {}", text::head(why.trim(), 200));
    };
    let report = answer["result"].as_str().unwrap_or_default().trim();
    if report.is_empty() {
        bail!("claude returned no report");
    }
    if answer["is_error"] == true {
        bail!("{}", text::head(report, 300));
    }
    Ok(report.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
    }

    #[test]
    fn percentages_and_resets_but_not_the_shares() {
        let report = "Current session: 38% used · 37m of 5h · resets Dec 18, 1:40am (America/Maceio)\nCurrent week (all models): 12.5% used · resets Dec 22, 9am (America/Maceio)\n\n  49%  Start fresh\n";
        let l = read_report(report, at(2026, 12, 17, 22, 0)).unwrap();
        assert_eq!((l.session, l.week), (Some(0.38), Some(0.125)));
        assert_eq!(l.session_resets, Some(at(2026, 12, 18, 1, 40).timestamp()));
        assert_eq!(l.week_resets, Some(at(2026, 12, 22, 9, 0).timestamp()));
        assert_eq!(read_report("Last 24h\n  49%  Start fresh\n", Local::now()), None);
    }

    #[test]
    fn the_year_of_a_reset() {
        let now = at(2026, 12, 30, 12, 0);
        assert_eq!(reset_time("· resets Jan 2, 9am", now), Some(at(2027, 1, 2, 9, 0).timestamp()));
        assert_eq!(reset_time("· resets Jan 5, 2027, 12pm", now), Some(at(2027, 1, 5, 12, 0).timestamp()));
        assert_eq!(reset_time("· day 5 of 7", now), None);
    }

    #[test]
    fn a_reset_that_passed_does_not_stay() {
        let before =
            PlanLimits { session: Some(0.9), week: Some(0.3), session_resets: Some(5), week_resets: Some(500), at: 0 };
        let report = |session, week, session_resets| PlanLimits {
            session,
            week,
            session_resets,
            week_resets: None,
            at: 100_000,
        };
        let l = after_report(Some(&before), &report(Some(0.05), Some(0.4), None));
        assert_eq!((l.session, l.session_resets, l.week, l.week_resets), (Some(0.05), None, Some(0.4), Some(500)));
        let l = after_report(Some(&before), &report(Some(0.05), None, Some(700)));
        assert_eq!((l.session_resets, l.week, l.week_resets), (Some(700), Some(0.3), Some(500)));
    }
}
