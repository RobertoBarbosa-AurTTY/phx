//! The free model: DeepSeek through SandBase. Each key has 200 requests per UTC day, a request being one call to the model,
//! tool rounds included; that is why the proxy counts them, not the answers.
use crate::counter::Counter;
use crate::keys::Key;
use chrono::{DateTime, Days, Local, NaiveTime, Utc};
use phx_base::{format, paths};
use std::sync::Mutex;

pub const API: &str = "https://api.sandbase.ai";
pub const DEFAULT: &str = "deepseek/deepseek-v4.1-flash:free";
pub const KEY_LIMIT: u32 = 200;

/// The name sent to SandBase: `free`, or `free:<any of its models>`.
pub fn api_name(model: &str) -> &str {
    model.strip_prefix("free:").unwrap_or(DEFAULT)
}

pub fn utc_day() -> String {
    format::day(&Utc::now())
}

/// When the count starts over, in the user's hour.
pub fn resets_at() -> String {
    let next = Utc::now().date_naive() + Days::new(1);
    let at: DateTime<Local> = next.and_time(NaiveTime::MIN).and_utc().into();
    format::clock(&at)
}

/// What the other computers used, as of the last sync: (day, count).
static OTHERS: Mutex<(String, u32)> = Mutex::new((String::new(), 0));

pub struct Quota(Counter);

impl Default for Quota {
    fn default() -> Self {
        Self(Counter { file: paths::state().join("free-quota.json") })
    }
}

impl Quota {
    pub fn at(file: std::path::PathBuf) -> Self {
        Self(Counter { file })
    }

    pub fn limit() -> u32 {
        if Key::SandbaseB.read().is_some() { 2 * KEY_LIMIT } else { KEY_LIMIT }
    }

    /// The status bar warns from here, while there is still room to finish the thought.
    pub fn warn_at() -> u32 {
        Self::limit() * 4 / 5
    }

    fn others() -> u32 {
        let others = OTHERS.lock().unwrap_or_else(|e| e.into_inner());
        if others.0 == utc_day() { others.1 } else { 0 }
    }

    /// This computer alone: what goes to the database.
    pub fn own(&self) -> u32 {
        self.0.used(&utc_day())
    }

    /// Every computer: what the limit counts.
    pub fn used(&self) -> u32 {
        self.own() + Self::others()
    }

    /// Counts a request; false when the day is spent, and it must not go out.
    pub fn take(&self) -> bool {
        self.0.take(&utc_day(), Self::limit().saturating_sub(Self::others()))
    }

    /// What a sync brought: this computer's own count (kept through a reinstall) and the sum of the others.
    pub fn synced(&self, day: &str, own: u32, others: u32) {
        if day == utc_day() {
            self.0.raise(day, own);
            *OTHERS.lock().unwrap_or_else(|e| e.into_inner()) = (day.into(), others);
        }
    }
}

pub fn limit_reached() -> String {
    format!("free daily limit reached ({0}/{0}). Resets at {1}.", Quota::limit(), resets_at())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_others_count_in_the_total_and_an_older_day_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let q = Quota::at(dir.path().join("q.json"));
        assert!(q.take());
        q.synced("2020-01-01", 90, 50);
        assert_eq!((q.own(), q.used()), (1, 1));
        q.synced(&utc_day(), 3, 50);
        assert_eq!((q.own(), q.used()), (3, 53));
        q.synced(&utc_day(), 0, Quota::limit());
        assert!(!q.take(), "spent on the other computers");
        q.synced(&utc_day(), 0, 0);
    }

    #[test]
    fn names() {
        assert_eq!((api_name("free"), api_name("free:z-ai/glm")), (DEFAULT, "z-ai/glm"));
    }
}
