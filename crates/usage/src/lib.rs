//! What each answer used: the history of `/spending`, the calls of `/trace`, and the panels of today.
pub mod dashboard;
pub mod delegations;
pub mod today;
pub mod trace;

use chrono::{DateTime, Days, Local, NaiveTime};
use phx_base::{format, jsonl, paths};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One answer: a line of the history here, and a row of the sync database.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    /// Random: sending it twice is harmless.
    pub id: String,
    pub at: String,
    pub machine: String,
    pub project: String,
    pub model: String,
    /// `claude`, `deepseek`, `free` or `grok`.
    pub provider: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cache_read: u64,
    /// `None` when a plan pays for it.
    pub cost_usd: Option<f64>,
    pub duration_ms: u64,
    pub ok: bool,
}

impl Row {
    pub fn tokens(&self) -> u64 {
        self.tokens_in + self.tokens_out + self.cache_read
    }
}

pub fn file() -> PathBuf {
    paths::state().join("usage.jsonl")
}

pub fn read(file: &Path) -> Vec<Row> {
    jsonl::read(file)
}

/// Adds an answer, with its id and time. A turn never fails because of its history.
pub fn record(file: &Path, row: Row) {
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let _ = jsonl::append(file, &Row { id: uuid::Uuid::new_v4().to_string(), at, ..row });
}

/// The user's time of an entry.
fn when(at: &str) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(at).ok().map(Into::into)
}

/// Midnight, `days` days ago.
pub fn start_of_day(now: DateTime<Local>, days: u64) -> DateTime<Local> {
    let day = now.date_naive().checked_sub_days(Days::new(days)).unwrap_or_default();
    day.and_time(NaiveTime::MIN).and_local_timezone(Local).earliest().unwrap_or(now)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    pub provider: String,
    pub answers: u64,
    pub cost: f64,
    pub tokens: u64,
    pub ms: u64,
}

#[derive(Debug, Default)]
pub struct Report {
    pub days: u32,
    pub all: Part,
    pub errors: u64,
    pub by_day: Vec<Part>,
    pub by_model: Vec<Part>,
    pub by_machine: Vec<Part>,
    /// The busiest minute of the free model.
    pub free_peak: u64,
}

fn add(to: &mut Vec<Part>, name: &str, row: &Row) {
    let at = to.iter().position(|p| p.name == name).unwrap_or_else(|| {
        to.push(Part { name: name.into(), provider: row.provider.clone(), ..Part::default() });
        to.len() - 1
    });
    to[at].count(row);
}

impl Part {
    fn count(&mut self, row: &Row) {
        self.answers += 1;
        self.cost += row.cost_usd.unwrap_or(0.0);
        self.tokens += row.tokens();
        self.ms += row.duration_ms;
    }
}

/// The last `days` days, today included.
pub fn summarize(rows: &[Row], days: u32, now: DateTime<Local>) -> Report {
    let since = start_of_day(now, u64::from(days.saturating_sub(1)));
    let mut r = Report { days, ..Report::default() };
    for n in (0..u64::from(days)).rev() {
        r.by_day.push(Part { name: format::day_month(&start_of_day(now, n)), ..Part::default() });
    }
    let mut minutes: HashMap<&str, u64> = HashMap::new();
    for row in rows {
        let Some(at) = when(&row.at).filter(|at| (since..=now).contains(at)) else { continue };
        r.all.count(row);
        r.errors += u64::from(!row.ok);
        add(&mut r.by_day, &format::day_month(&at), row);
        add(&mut r.by_model, &row.model, row);
        add(&mut r.by_machine, &row.machine, row);
        if row.provider == "free" {
            *minutes.entry(row.at.get(..16).unwrap_or(&row.at)).or_default() += 1;
        }
    }
    r.free_peak = minutes.into_values().max().unwrap_or(0);
    r.by_model.sort_by_key(|p| std::cmp::Reverse(p.answers));
    r.by_machine.sort_by_key(|p| std::cmp::Reverse(p.answers));
    r
}

/// The message of `/spending`. `source`: which computers it is of.
pub fn report(r: &Report, source: &str) -> String {
    use format::{compact, money};
    let head = format!("**Spending · last {} days**", r.days);
    if r.all.answers == 0 {
        return format!("{head}\n\nNo answers recorded yet: history counts from this version on. Source: {source}.");
    }
    let errors = if r.errors > 0 { format!(" · {} with errors", r.errors) } else { String::new() };
    let mut out = format!("{head} · {} answers · {} paid{errors}\n\n```chart\n", r.all.answers, money(r.all.cost));
    let paid = r.all.cost > 0.0;
    out += if paid { "title: spending per day (US$)\n" } else { "title: answers per day\n" };
    for d in &r.by_day {
        let value = if paid { ((d.cost * 1e4).round() / 1e4).to_string() } else { d.answers.to_string() };
        out += &format!("{}: {value}\n", d.name);
    }
    out += "```\n\n| model | answers | tokens | avg time | cost |\n|---|---:|---:|---:|---:|\n";
    for m in &r.by_model {
        let cost = match m.provider.as_str() {
            "deepseek" => money(m.cost),
            "free" => "free".into(),
            _ => "plan".into(),
        };
        let seconds = m.ms as f64 / m.answers as f64 / 1000.0;
        out += &format!("| {} | {} | {} | {seconds:.1} s | {cost} |\n", m.name, m.answers, compact(m.tokens));
    }
    out += "\n| computer | answers | cost |\n|---|---:|---:|\n";
    for k in &r.by_machine {
        out += &format!("| {} | {} | {} |\n", k.name, k.answers, money(k.cost));
    }
    if r.free_peak > 0 {
        let pct = (r.free_peak as f64 / 30.0 * 100.0).round();
        let mark = if pct >= 80.0 { "WARNING" } else { "NOTE" };
        let s = if r.free_peak == 1 { "" } else { "s" };
        out += &format!(
            "\n> [!{mark}]\n> Free (SandBase): peak of {} request{s} in one minute, {pct}% of the 30/min limit.\n",
            r.free_peak
        );
    }
    out + &format!("\nClaude is billed by the plan and shows as \"plan\". Source: {source}.")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::TimeZone;

    pub(crate) fn noon() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 20, 12, 0, 0).unwrap()
    }
    pub(crate) fn row(provider: &str, model: &str, hours_ago: i64, cost: Option<f64>) -> Row {
        Row {
            at: (noon() - chrono::Duration::hours(hours_ago)).to_rfc3339(),
            machine: "home".into(),
            project: "shop".into(),
            model: model.into(),
            provider: provider.into(),
            tokens_in: 100,
            tokens_out: 10,
            cache_read: 1000,
            cost_usd: cost,
            duration_ms: 2000,
            ok: true,
            ..Row::default()
        }
    }

    #[test]
    fn adds_up_by_day_model_and_computer() {
        let mut other = row("deepseek", "flash", 25, Some(0.5));
        (other.machine, other.ok) = ("work".into(), false);
        let rows = [
            row("claude", "sonnet", 0, None),
            row("claude", "sonnet", 1, None),
            other,
            row("claude", "old", 24 * 9, None),
        ];
        let r = summarize(&rows, 7, noon());
        assert_eq!((r.all.answers, r.all.cost, r.errors, r.by_day.len()), (3, 0.5, 1, 7));
        assert_eq!((r.by_day[6].answers, r.by_day[5].answers), (2, 1));
        assert_eq!((r.by_model[0].name.as_str(), r.by_model[0].tokens), ("sonnet", 2220));
        let text = report(&r, "every computer");
        assert!(text.contains("| sonnet | 2 | 2.2k | 2.0 s | plan |"), "{text}");
        assert!(text.contains("| flash | 1 | 1.1k | 2.0 s | $0.50 |") && text.contains("19/12: 0.5"));
    }

    #[test]
    fn the_busiest_minute_of_the_free_model_and_nothing_at_all() {
        let r = summarize(&vec![row("free", "free", 0, Some(0.0)); 24], 1, noon());
        assert_eq!(r.free_peak, 24);
        assert!(report(&r, "x").contains("> [!WARNING]\n> Free (SandBase): peak of 24 requests in one minute, 80%"));
        assert!(report(&summarize(&[], 7, noon()), "x").contains("No answers recorded yet"));
    }

    #[test]
    fn what_is_recorded_is_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("u.jsonl");
        record(&file, Row { model: "m".into(), ..Row::default() });
        let rows = read(&file);
        assert!(rows.len() == 1 && rows[0].id.len() == 36 && when(&rows[0].at).is_some());
        record(Path::new("/proc/no/u.jsonl"), Row::default());
    }
}
