//! The free model: DeepSeek through SandBase. Each key has 200 requests per UTC day, a request being one call to the model,
//! tool rounds included; that is why the proxy counts them, not the answers.
use crate::counter::Counter;
use crate::keys::Key;
use chrono::{DateTime, Days, Local, NaiveTime, Utc};
use phx_base::{format, paths};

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

    pub fn used(&self) -> u32 {
        self.0.used(&utc_day())
    }

    /// Counts a request; false when the day is spent, and it must not go out.
    pub fn take(&self) -> bool {
        self.0.take(&utc_day(), Self::limit())
    }
}

pub fn limit_reached() -> String {
    format!("free daily limit reached ({0}/{0}). Resets at {1}.", Quota::limit(), resets_at())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!((api_name("free"), api_name("free:z-ai/glm")), (DEFAULT, "z-ai/glm"));
    }
}
