//! Did the code handed to DeepSeek pay off? The hit rate is the share of patches the review let in; one applied without a
//! green test counts apart, because nobody verified it.
use crate::when;
use chrono::{DateTime, Local};
use phx_models::delegate::{Event, Level, What};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OfLevel {
    pub level: Level,
    pub patches: u64,
    pub applied: u64,
    pub cost: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub total: u64,
    pub patches: u64,
    pub test_passed: u64,
    pub applied: u64,
    pub applied_with_proof: u64,
    pub discarded: u64,
    /// Waiting for a decision.
    pub pending: u64,
    pub empty: u64,
    pub failed: u64,
    pub cost: f64,
    pub cost_per_applied: Option<f64>,
    /// Of the patches decided, how many were good.
    pub hit_rate: Option<f64>,
    pub by_level: Vec<OfLevel>,
}

/// Those that started at or after `since`.
pub fn summarize(events: &[Event], since: DateTime<Local>) -> Summary {
    let decided = |e: &&Event| matches!(e.event, What::Applied | What::Discarded);
    let decisions: HashMap<&str, What> = events.iter().filter(decided).map(|e| (e.id.as_str(), e.event)).collect();
    let mut r = Summary::default();
    for e in events.iter().filter(|e| !decided(e) && when(&e.at).is_some_and(|at| at >= since)) {
        let cost = e.cost.unwrap_or(0.0);
        r.total += 1;
        r.cost += cost;
        r.empty += u64::from(e.event == What::Empty);
        r.failed += u64::from(e.event == What::Failed);
        if e.event != What::Created {
            continue;
        }
        let green = e.test == Some(0);
        let decision = decisions.get(e.id.as_str());
        let applied = u64::from(decision == Some(&What::Applied));
        r.patches += 1;
        r.test_passed += u64::from(green);
        r.applied += applied;
        r.applied_with_proof += applied * u64::from(green);
        r.discarded += u64::from(decision == Some(&What::Discarded));
        r.pending += u64::from(decision.is_none());
        let Some(level) = e.level else { continue };
        let at = r.by_level.iter().position(|l| l.level == level).unwrap_or_else(|| {
            r.by_level.push(OfLevel { level, patches: 0, applied: 0, cost: 0.0 });
            r.by_level.len() - 1
        });
        let of = &mut r.by_level[at];
        (of.patches, of.applied, of.cost) = (of.patches + 1, of.applied + applied, of.cost + cost);
    }
    let share = |a: f64, b: u64| (b > 0).then_some(a / b as f64);
    r.hit_rate = share(r.applied as f64, r.applied + r.discarded);
    r.cost_per_applied = share(r.cost, r.applied);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::noon;

    #[test]
    fn only_decided_patches_make_the_hit_rate() {
        let e = |id: &str, event, test, days: i64| Event {
            at: (noon() - chrono::Duration::days(days)).to_rfc3339(),
            id: id.into(),
            event,
            test,
            cost: Some(0.1),
            level: Some(Level::Flash),
            ..Event::default()
        };
        let events = [
            e("a", What::Created, Some(0), 0),
            e("a", What::Applied, None, 0),
            e("b", What::Created, None, 0),
            e("b", What::Applied, None, 0),
            e("c", What::Created, Some(1), 0),
            e("c", What::Discarded, None, 0),
            e("d", What::Created, Some(0), 0),
            e("f", What::Failed, None, 0),
            e("g", What::Empty, None, 0),
            e("old", What::Created, Some(0), 40),
        ];
        let r = summarize(&events, noon() - chrono::Duration::days(1));
        assert_eq!((r.total, r.patches, r.test_passed, r.applied, r.applied_with_proof), (6, 4, 2, 2, 1));
        assert_eq!((r.discarded, r.pending, r.empty, r.failed), (1, 1, 1, 1));
        assert!((r.hit_rate.unwrap() - 2.0 / 3.0).abs() < 1e-9 && (r.cost_per_applied.unwrap() - 0.3).abs() < 1e-9);
        assert_eq!((r.by_level[0].patches, r.by_level[0].applied), (4, 2));
        assert_eq!(summarize(&[], noon()).hit_rate, None);
    }
}
