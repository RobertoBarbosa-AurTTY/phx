//! DeepSeek, paid per use: its names, prices, peak hours and balance.
use crate::keys::Key;
use chrono::{DateTime, Datelike, Duration, Local, Timelike, Utc, Weekday};
use phx_base::format;
use phx_domain::model;
use phx_domain::session::ModelTokens;
use serde_json::Value;

pub const API: &str = "https://api.deepseek.com/anthropic";
pub const FLASH: &str = "deepseek-flash";
pub const PRO: &str = "deepseek-v4-pro";

/// The name sent to the API.
pub fn api_name(name: &str) -> String {
    match model::normalize(name).as_str() {
        "deepclaude-pro" => PRO.into(),
        "deepclaude-flash" => FLASH.into(),
        other => other.into(),
    }
}

/// USD per million tokens: read from the cache, not in the cache, written by the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Price {
    pub hit: f64,
    pub miss: f64,
    pub out: f64,
}

/// At peak; the rest of the time costs half. <https://api-docs.deepseek.com/quick_start/pricing> (checked 2026-12-12).
/// A name it does not know is charged as Flash, never as nothing.
pub fn peak_price(name: &str) -> Price {
    if api_name(name) == PRO {
        Price { hit: 0.044, miss: 1.32, out: 3.96 }
    } else {
        Price { hit: 0.006, miss: 0.3, out: 1.2 }
    }
}

pub fn price(name: &str, at: DateTime<Utc>) -> Price {
    let Price { hit, miss, out } = peak_price(name);
    let f = if is_peak(at) { 1.0 } else { 0.5 };
    Price { hit: hit * f, miss: miss * f, out: out * f }
}

impl Price {
    /// What goes into the cache is charged as not found there.
    pub fn cost(self, t: &ModelTokens) -> f64 {
        let miss = (t.input_tokens + t.cache_creation_input_tokens) as f64;
        (miss * self.miss + t.cache_read_input_tokens as f64 * self.hit + t.output_tokens as f64 * self.out) / 1e6
    }
}

pub fn cost<'a>(usage: impl IntoIterator<Item = (&'a String, &'a ModelTokens)>, at: DateTime<Utc>) -> f64 {
    usage.into_iter().map(|(name, tokens)| price(name, at).cost(tokens)).sum()
}

/// UTC hours, Monday to Friday. The holidays of China are cheaper too, but are not known here.
const PEAK: [(u32, u32); 2] = [(1, 4), (6, 10)];

fn is_peak(at: DateTime<Utc>) -> bool {
    let weekend = matches!(at.weekday(), Weekday::Sat | Weekday::Sun);
    !weekend && PEAK.iter().any(|(from, to)| (*from..*to).contains(&at.hour()))
}

/// Whether it is peak, and when that changes.
pub fn peak(now: DateTime<Utc>) -> (bool, DateTime<Utc>) {
    let peak = is_peak(now);
    let hour =
        now - Duration::seconds((now.timestamp()).rem_euclid(3600)) - Duration::nanoseconds(now.nanosecond().into());
    let next = (1..24 * 8).map(|h| hour + Duration::hours(h)).find(|t| is_peak(*t) != peak);
    (peak, next.unwrap_or(hour))
}

/// `22:00–01:00 and 03:00–07:00`, in the user's hour.
pub fn peak_hours_local() -> String {
    let today = Utc::now().date_naive();
    let local = |h: u32| {
        today.and_hms_opt(h, 0, 0).map(|t| format::clock(&t.and_utc().with_timezone(&Local))).unwrap_or_default()
    };
    PEAK.map(|(from, to)| format!("{}–{}", local(from), local(to))).join(" and ")
}

/// USD in the account; `None` without a key or without an answer.
pub async fn balance() -> Option<f64> {
    let request =
        reqwest::Client::new().get("https://api.deepseek.com/user/balance").bearer_auth(Key::Deepseek.read()?);
    let answer = request.timeout(std::time::Duration::from_secs(10)).send().await.ok()?.error_for_status().ok()?;
    let body: Value = answer.json().await.ok()?;
    let usd = body["balance_infos"].as_array()?.iter().find(|b| b["currency"] == "USD");
    Some(usd.and_then(|b| b["total_balance"].as_str()?.parse().ok()).unwrap_or(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    #[test]
    fn every_way_of_naming_a_tier_reaches_the_api() {
        assert_eq!(["deepclaude pro", "deepseek-v4-pro"].map(api_name), [PRO, PRO]);
        assert_eq!(["deepseek", "deepclaude-flash"].map(api_name), [FLASH, FLASH]);
    }

    #[test]
    fn each_kind_of_token_has_its_price() {
        let million = 1_000_000;
        let t = ModelTokens {
            input_tokens: million,
            output_tokens: million,
            cache_read_input_tokens: million,
            cache_creation_input_tokens: million,
        };
        let peak = at("2026-12-29T02:00:00Z");
        assert!((price(FLASH, peak).cost(&t) - (0.6 + 0.006 + 1.2)).abs() < 1e-9);
        assert!((price("unknown", at("2026-12-29T12:00:00Z")).cost(&t) - 0.903).abs() < 1e-9);
    }

    #[test]
    fn the_peak_says_when_it_ends_and_skips_the_weekend() {
        assert_eq!(peak(at("2026-12-29T02:10:30Z")), (true, at("2026-12-29T04:00:00Z")));
        assert_eq!(peak(at("2026-12-25T10:00:00Z")), (false, at("2026-12-28T01:00:00Z")));
    }
}
