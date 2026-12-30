//! Calls of a day, in a small file: `{"day":"2026-12-29","used":3}`. Another day starts at zero.
use phx_base::files;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Counter {
    pub file: PathBuf,
}

/// Two requests of this process never count as one.
static WRITING: Mutex<()> = Mutex::new(());

impl Counter {
    pub fn used(&self, day: &str) -> u32 {
        let saved = files::read_json(&self.file).filter(|v| v["day"] == day);
        saved.and_then(|v| v["used"].as_u64()).map_or(0, |n| n.min(u32::MAX.into()) as u32)
    }

    /// Counts one more unless `limit` was reached; false when it was.
    pub fn take(&self, day: &str, limit: u32) -> bool {
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let used = self.used(day);
        if used < limit {
            self.write(day, used + 1);
        }
        used < limit
    }

    /// Goes up to a count kept elsewhere (this computer was reinstalled), never down.
    pub fn raise(&self, day: &str, used: u32) {
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        if used > self.used(day) {
            self.write(day, used);
        }
    }

    fn write(&self, day: &str, used: u32) {
        // A count that was not saved must not stop the request it counts.
        let _ = files::write(&self.file, json!({ "day": day, "used": used }).to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_at_the_limit_and_starts_over_the_next_day() {
        let dir = tempfile::tempdir().unwrap();
        let c = Counter { file: dir.path().join("a/n.json") };
        assert_eq!([c.take("1", 2), c.take("1", 2), c.take("1", 2)], [true, true, false]);
        assert_eq!((c.used("1"), c.used("2")), (2, 0));
        c.raise("1", 1);
        assert_eq!(c.used("1"), 2);
        c.raise("1", 9);
        assert_eq!(c.used("1"), 9);
        assert!(c.take("2", 1));
    }
}
