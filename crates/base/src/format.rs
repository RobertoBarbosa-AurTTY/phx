//! How numbers, money and dates are written, the same in every panel.
use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};

/// Milliseconds since the epoch, the clock of every saved file.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn local(ms: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms).single().unwrap_or_else(Local::now)
}

/// 950, 9.4k, 31k, 1.0M
pub fn compact(n: u64) -> String {
    let f = n as f64;
    match n {
        0..1000 => n.to_string(),
        1000..9950 => format!("{:.1}k", f / 1e3),
        9950..999_500 => format!("{}k", (f / 1e3).round()),
        _ => format!("{:.1}M", f / 1e6),
    }
}

/// An amount in a report: $0, $0.0042, $0.12, $3.50
pub fn money(v: f64) -> String {
    if v == 0.0 { "$0".into() } else { format!("${v:.*}", if v < 0.01 { 4 } else { 2 }) }
}

/// An amount that grows while you look: cents need more digits than dollars to move at all.
pub fn usd(v: f64) -> String {
    let digits = if v < 0.01 {
        4
    } else if v < 1.0 {
        3
    } else {
        2
    };
    if v == 0.0 { "$0".into() } else { format!("${v:.digits$}") }
}

/// 2026-12-27
pub fn day<T: TimeZone>(d: &DateTime<T>) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day())
}

/// 27/12
pub fn day_month<T: TimeZone>(d: &DateTime<T>) -> String {
    format!("{:02}/{:02}", d.day(), d.month())
}

/// 14:05
pub fn clock<T: TimeZone>(d: &DateTime<T>) -> String {
    format!("{:02}:{:02}", d.hour(), d.minute())
}

/// "12s", "2m05": how long something has been running.
pub fn elapsed(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    if s < 60 { format!("{s}s") } else { format!("{}m{:02}", s / 60, s % 60) }
}

/// "now", "12 min", "today 14:05", "yesterday", "27/12"
pub fn relative_time(ms: i64) -> String {
    let (d, now) = (local(ms), Local::now());
    let ago = now.timestamp_millis() - ms;
    let days = (now.date_naive() - d.date_naive()).num_days();
    match (ago, days) {
        (..300_000, _) => "now".into(),
        (..3_600_000, _) => format!("{} min", (ago as f64 / 60_000.0).round()),
        (_, 0) => format!("today {}", clock(&d)),
        (_, 1) => "yesterday".into(),
        _ => day_month(&d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        let got: Vec<_> = [950, 9400, 31_000, 999_499, 1_000_000].into_iter().map(compact).collect();
        assert_eq!(got, ["950", "9.4k", "31k", "999k", "1.0M"]);
        assert_eq!([money(0.0), money(0.0042), money(0.12), money(3.5)], ["$0", "$0.0042", "$0.12", "$3.50"]);
        assert_eq!([usd(0.0), usd(0.0042), usd(0.123), usd(3.5)], ["$0", "$0.0042", "$0.123", "$3.50"]);
        assert_eq!([elapsed(12_300), elapsed(125_000)], ["12s", "2m05"]);
    }

    #[test]
    fn times() {
        assert_eq!(relative_time(now_ms() - 1000), "now");
        assert_eq!(relative_time(now_ms() - 12 * 60_000), "12 min");
    }
}
