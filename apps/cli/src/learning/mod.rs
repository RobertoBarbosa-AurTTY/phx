//! Is phx getting better, and where? The models never learn from use: what improves is phx around them (books, prompts, which
//! model gets which task). The proof is the same fixed tasks (`tasks`), measured again over time (`bench`).
//!
//! `summarize` is pure; `overlays/learning.rs` draws what it says.
pub mod bench;
mod map;
mod tasks;

pub use map::{MapBook, MapLink, Section};

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, Utc};
use phx_base::{jsonl, paths};
use phx_pages::library;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

/// From here on a model is good enough for a kind of task.
pub const GOOD: f64 = 0.8;

fn bench_file() -> PathBuf {
    paths::state().join("bench.jsonl")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Code,
    Summary,
    Extraction,
    Reasoning,
    Books,
}
pub const KINDS: [Kind; 5] = [Kind::Code, Kind::Summary, Kind::Extraction, Kind::Reasoning, Kind::Books];

/// One execution of a task.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub at: DateTime<Utc>,
    /// Version of the tasks: results of different sets are never compared.
    pub set: u32,
    /// One measurement, and the repetition in it.
    pub run: String,
    pub rep: u32,
    pub task: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub model: String,
    pub ok: bool,
    pub cost_usd: f64,
    pub ms: u64,
}

/// `/learning mark`: what changed, and when.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Event {
    pub at: DateTime<Utc>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Question {
    pub book: String,
    pub pages: Vec<u32>,
    pub ok: bool,
}

/// One test of the search in the books.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Eval {
    pub questions: Vec<Question>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    pub bench: Vec<Row>,
    pub events: Vec<Event>,
    pub evals: Vec<Eval>,
    pub books: Vec<MapBook>,
    pub links: Vec<MapLink>,
}

impl Data {
    /// Takes a moment: the links between the books are computed.
    pub fn read() -> Self {
        let (books, links) = map::read().unwrap_or_default();
        Self {
            bench: jsonl::read(&bench_file()),
            events: jsonl::read(&paths::state().join("learning-events.jsonl")),
            evals: jsonl::read(&library::index().with_file_name("evals.jsonl")),
            books,
            links,
        }
    }

    pub fn read_bench(&mut self) {
        self.bench = jsonl::read(&bench_file());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Good,
    Mid,
    Bad,
    None,
}

impl Level {
    pub fn of(rate: Option<f64>) -> Self {
        match rate {
            None => Self::None,
            Some(r) if r >= GOOD => Self::Good,
            Some(r) if r >= 0.5 => Self::Mid,
            Some(_) => Self::Bad,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Week {
    /// Its Monday.
    pub start: NaiveDate,
    pub accuracy: f64,
    /// The worst and the best repetition: how much the score moves by chance.
    pub low: f64,
    pub high: f64,
    pub runs: usize,
    /// None when nothing was right.
    pub cost_per_right: Option<f64>,
    pub events: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Score {
    pub rate: f64,
    pub n: usize,
    /// Of each execution, on average.
    pub cost: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BookScore {
    pub book: MapBook,
    pub rate: Option<f64>,
    /// Of each section.
    pub levels: Vec<Level>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// The one of the curve.
    pub model: Option<String>,
    pub tasks: usize,
    pub weeks: Vec<Week>,
    /// Failed in both of the last two weeks measured; None before there are two.
    pub repeated: Option<Vec<String>>,
    /// The most measured first.
    pub models: Vec<String>,
    /// The latest week of each model.
    pub scores: HashMap<String, HashMap<Kind, Score>>,
    /// The cheapest that is good, for each kind of task.
    pub best: HashMap<Kind, String>,
    pub books: Vec<BookScore>,
    pub links: Vec<MapLink>,
}

fn week_of(at: DateTime<Utc>) -> NaiveDate {
    let day = at.with_timezone(&Local).date_naive();
    day - Days::new(day.weekday().num_days_from_monday().into())
}

fn rate(oks: impl IntoIterator<Item = bool>) -> f64 {
    let (right, n) = oks.into_iter().fold((0, 0), |(right, n), ok| (right + usize::from(ok), n + 1));
    right as f64 / n.max(1) as f64
}

fn group<'a, K: Ord>(rows: &[&'a Row], key: impl Fn(&'a Row) -> K) -> BTreeMap<K, Vec<&'a Row>> {
    let mut out = BTreeMap::<K, Vec<&Row>>::new();
    for row in rows {
        out.entry(key(row)).or_default().push(row);
    }
    out
}

fn right(rows: &[&Row]) -> f64 {
    rate(rows.iter().map(|r| r.ok))
}

fn week(start: NaiveDate, rows: &[&Row], events: Vec<String>) -> Week {
    let reps: Vec<f64> = group(rows, |r| (&r.run, r.rep)).values().map(|rows| right(rows)).collect();
    let cost: f64 = rows.iter().map(|r| r.cost_usd).sum();
    let hits = rows.iter().filter(|r| r.ok).count();
    Week {
        start,
        accuracy: right(rows),
        low: reps.iter().copied().fold(1.0, f64::min),
        high: reps.iter().copied().fold(0.0, f64::max),
        runs: reps.len(),
        cost_per_right: (hits > 0).then_some(cost / hits as f64),
        events,
    }
}

pub fn summarize(data: &Data, wanted: Option<&str>) -> Summary {
    let set = data.bench.iter().map(|r| r.set).max();
    let rows: Vec<&Row> = data.bench.iter().filter(|r| Some(r.set) == set).collect();
    let by_model = group(&rows, |r| r.model.as_str());
    let mut models: Vec<_> =
        by_model.iter().map(|(m, rows)| (*m, group(rows, |r| week_of(r.at)), rows.len())).collect();
    models.sort_by_key(|(_, weeks, n)| std::cmp::Reverse((weeks.len(), *n)));
    // The curve follows one model, the most measured: mixing them would move it by itself.
    let followed = models.iter().find(|(m, ..)| Some(*m) == wanted).or(models.first());
    let weeks = followed.map(|(_, weeks, _)| weeks.clone()).unwrap_or_default();

    // A change is noted on the first week measured from it on: that is where it can show.
    let starts: Vec<NaiveDate> = weeks.keys().copied().collect();
    let shows = |e: &Event| starts.iter().find(|w| **w >= week_of(e.at)).copied();
    let events = |w: NaiveDate| data.events.iter().filter(|e| shows(e) == Some(w)).map(|e| e.text.clone()).collect();

    let failed = |rows: &[&Row]| -> Vec<String> {
        group(rows, |r| r.task.as_str()).into_iter().filter(|(_, l)| right(l) < 0.5).map(|(t, _)| t.into()).collect()
    };
    let mut last = weeks.values().rev();
    let repeated = last.next().zip(last.next()).map(|(now, before)| {
        let before = failed(before);
        failed(now).into_iter().filter(|t| before.contains(t)).collect()
    });

    let mut scores = HashMap::new();
    for (model, weeks, _) in &models {
        let latest = weeks.values().next_back().map(Vec::as_slice).unwrap_or_default();
        let of = |kind: Kind| {
            let rows: Vec<&Row> = latest.iter().filter(|r| r.kind == kind).copied().collect();
            let cost = rows.iter().map(|r| r.cost_usd).sum::<f64>() / rows.len().max(1) as f64;
            (!rows.is_empty()).then(|| (kind, Score { rate: right(&rows), n: rows.len(), cost }))
        };
        scores.insert(model.to_string(), KINDS.into_iter().filter_map(of).collect::<HashMap<_, _>>());
    }
    let best = KINDS.into_iter().filter_map(|kind| {
        let good = scores.iter().filter_map(|(m, s)| Some((m, s.get(&kind).filter(|s| s.rate >= GOOD)?)));
        let cheapest = good.min_by(|(_, a), (_, b)| a.cost.total_cmp(&b.cost).then(b.rate.total_cmp(&a.rate)))?;
        Some((kind, cheapest.0.clone()))
    });
    let best = best.collect();

    let questions = data.evals.last().map(|e| e.questions.as_slice()).unwrap_or_default();
    let books = data.books.iter().map(|book| {
        let mine: Vec<&Question> = questions.iter().filter(|q| q.book == book.slug).collect();
        let score = |about: &[&Question]| (!about.is_empty()).then(|| rate(about.iter().map(|q| q.ok)));
        let level = |s: &Section| {
            let about = mine.iter().filter(|q| q.pages.iter().any(|p| (s.from..=s.to).contains(p)));
            Level::of(score(&about.copied().collect::<Vec<_>>()))
        };
        BookScore { rate: score(&mine), levels: book.sections.iter().map(level).collect(), book: book.clone() }
    });

    Summary {
        model: followed.map(|(m, ..)| m.to_string()),
        tasks: weeks.values().flatten().map(|r| &r.task).collect::<HashSet<_>>().len(),
        repeated,
        models: models.iter().map(|(m, ..)| m.to_string()).collect(),
        best,
        books: books.collect(),
        links: data.links.clone(),
        weeks: weeks.iter().map(|(start, rows)| week(*start, rows, events(*start))).collect(),
        scores,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn measured(day: &str, model: &str, task: &str, kind: Kind, rep: u32, ok: bool, cost_usd: f64) -> Row {
        let at = format!("{day}T12:00:00Z").parse().unwrap();
        let (task, model) = (task.into(), model.into());
        Row { at, set: 1, run: day.into(), rep, task, kind, model, ok, cost_usd, ms: 1 }
    }

    pub fn sample() -> Data {
        let mut bench = vec![];
        for (day, right) in [("2026-12-01", 0), ("2026-12-15", 1)] {
            for rep in 1..=2 {
                bench.push(measured(day, "sonnet", "a", Kind::Code, rep, right == 1 || rep == 1, 0.01));
                bench.push(measured(day, "sonnet", "b", Kind::Books, rep, false, 0.01));
            }
        }
        bench.push(measured("2026-12-15", "ollama:x", "a", Kind::Code, 1, true, 0.0));
        let old = Row { set: 0, ..measured("2026-12-20", "old", "a", Kind::Code, 1, true, 0.0) };
        bench.push(old);
        let event =
            |day: &str, text: &str| Event { at: format!("{day}T12:00:00Z").parse().unwrap(), text: text.into() };
        let question = |page, ok| Question { book: "one".into(), pages: vec![page], ok };
        let book =
            |slug: &str, title: &str| MapBook { slug: slug.into(), title: title.into(), sections: map::sections(30) };
        Data {
            bench,
            events: vec![
                event("2026-12-03", "same week"),
                event("2026-12-09", "new prompt"),
                event("2026-12-28", "later"),
            ],
            evals: vec![Eval { questions: vec![] }, Eval { questions: vec![question(1, true), question(8, false)] }],
            books: vec![book("one", "One: a book"), book("two", "Two")],
            links: vec![],
        }
    }

    #[test]
    fn the_curve_follows_one_model_and_shows_where_a_change_can_be_seen() {
        let s = summarize(&sample(), None);
        assert_eq!((s.model.as_deref(), s.tasks, s.models.len()), (Some("sonnet"), 2, 2));
        let shown: Vec<_> = s.weeks.iter().map(|w| (w.accuracy, w.low, w.high, w.events.join("+"))).collect();
        assert_eq!(shown, [(0.25, 0.0, 0.5, "same week".into()), (0.5, 0.5, 0.5, "new prompt".into())]);
        assert_eq!(s.weeks[0].start.to_string(), "2026-11-30");
        assert_eq!(s.weeks[0].cost_per_right, Some(0.04));
        assert_eq!(s.repeated.unwrap(), ["b"]);
        assert_eq!(summarize(&sample(), Some("ollama:x")).weeks.len(), 1);
    }

    #[test]
    fn the_cheapest_good_model_is_advised_and_each_stretch_of_a_book_has_a_level() {
        let s = summarize(&sample(), None);
        assert_eq!(s.best, HashMap::from([(Kind::Code, "ollama:x".to_string())]));
        assert_eq!(s.books[0].rate, Some(0.5));
        assert_eq!(s.books[0].levels[..3], [Level::Good, Level::Bad, Level::None]);
        assert_eq!(s.books[1].rate, None);
        assert_eq!(summarize(&Data::default(), None), Summary::default());
    }
}
