//! Demand tickets: one Markdown note per demand, with what was asked and how it was solved. The window, the terminal and
//! the tickets MCP share them, and they are the local copy of the table in the sync database.
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone};
use phx_base::{env, files, format, frontmatter, paths};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Open,
    Done,
    Cancelled,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Open, Self::Done, Self::Cancelled].into_iter().find(|s| s.name() == name)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ticket {
    pub id: u32,
    /// Its identity in the sync database: the note's name changes with the title.
    pub uid: String,
    pub title: String,
    pub status: Status,
    pub project: String,
    /// Local date and time, `YYYY-MM-DDTHH:MM`; older notes may have only the date.
    pub created: String,
    pub updated: String,
    /// When it was marked done, and the minutes since it was opened.
    pub delivered: Option<String>,
    pub minutes: Option<i64>,
    pub scope: String,
    /// The solution when done, the reason when cancelled.
    pub result: String,
    pub path: PathBuf,
}

#[derive(Debug, Default)]
pub struct Change {
    pub status: Option<Status>,
    pub result: Option<String>,
    pub title: Option<String>,
    pub scope: Option<String>,
}

pub fn folder() -> PathBuf {
    env::var("CTUI_TICKETS").map_or_else(|| paths::data().join("tickets"), PathBuf::from)
}

/// The hour the user saw, not UTC.
fn now() -> String {
    let d = Local::now();
    format!("{}T{}", format::day(&d), format::clock(&d))
}

pub fn parse_when(s: &str) -> Option<DateTime<Local>> {
    let day = NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()?;
    let time = s.get(..16).and_then(|s| NaiveDateTime::parse_from_str(&s.replace(' ', "T"), "%Y-%m-%dT%H:%M").ok());
    Local.from_local_datetime(&time.or_else(|| day.and_hms_opt(0, 0, 0))?).earliest()
}

/// `12/11 23:12`, for the screen.
pub fn short_when(s: &str) -> String {
    match parse_when(s) {
        None => s.into(),
        Some(d) if s.len() < 16 => format::day_month(&d),
        Some(d) => format!("{} {}", format::day_month(&d), format::clock(&d)),
    }
}

/// `45 min`, `3 h 10 min`, `2 d 4 h`.
pub fn duration(minutes: i64) -> String {
    let with = |big: i64, unit: &str, small: i64, small_unit: &str| match small {
        0 => format!("{big} {unit}"),
        n => format!("{big} {unit} {n} {small_unit}"),
    };
    match minutes {
        m if m < 60 => format!("{m} min"),
        m if m < 24 * 60 => with(m / 60, "h", m % 60, "min"),
        m => with(m / (24 * 60), "d", m % (24 * 60) / 60, "h"),
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Stats {
    pub delivered: usize,
    /// Minutes to deliver.
    pub average: Option<i64>,
    pub median: Option<i64>,
}

pub fn stats<'a>(tickets: impl IntoIterator<Item = &'a Ticket>) -> Stats {
    let done = tickets.into_iter().filter(|t| t.status == Status::Done);
    let mut minutes: Vec<i64> = done.filter_map(|t| t.minutes).collect();
    minutes.sort_unstable();
    let n = minutes.len();
    if n == 0 {
        return Stats::default();
    }
    let round = |sum: i64, n: usize| (sum as f64 / n as f64).round() as i64;
    let median = if n % 2 == 1 { minutes[n / 2] } else { round(minutes[n / 2 - 1] + minutes[n / 2], 2) };
    Stats { delivered: n, average: Some(round(minutes.iter().sum(), n)), median: Some(median) }
}

fn one_line(s: &str) -> String {
    s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The name of a ticket's note.
pub fn name_of(id: u32, title: &str) -> String {
    // What a file name, or a Markdown link to it, does not take.
    let title: String = title.chars().filter(|c| !"\\/:*?\"<>|#^[]".contains(*c) && !c.is_control()).collect();
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    format!("T-{id:04} {}.md", if title.is_empty() { "ticket" } else { title.trim() })
}

/// Stands for the uid of a note that has none.
pub fn legacy_uid(path: &Path) -> String {
    format!("note:{}", paths::base_name(path))
}

pub fn parse(text: &str, path: &Path) -> Option<Ticket> {
    static LINES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        [r"(?m)^#[ \t]+(.+)$", r"(?m)^\*\*Scope:\*\*[ \t]*(.*)$", r"(?m)^\*\*(?:Solution|Reason):\*\*[ \t]*(.*)$"]
            .map(|p| Regex::new(p).expect("a constant pattern"))
    });
    let (mut meta, body) = frontmatter::read(text)?;
    let id: u32 = meta.get("id")?.parse().ok().filter(|id| *id > 0)?;
    let line = |n: usize| LINES[n].captures(body).map(|m| m[1].trim().to_string());
    let mut take = |key: &str| meta.remove(key).filter(|v| !v.is_empty());
    let status = take("status").and_then(|s| Status::parse(&s)).unwrap_or_default();
    let created = take("created").unwrap_or_default();
    let done = status == Status::Done;
    Some(Ticket {
        id,
        // Notes from before the database have no uid: the file name stands in for it.
        uid: take("uid").unwrap_or_else(|| legacy_uid(path)),
        title: line(0).unwrap_or_else(|| format!("Ticket {id}")),
        status,
        project: take("project").unwrap_or_default(),
        updated: take("updated").unwrap_or_else(|| created.clone()),
        created,
        delivered: take("delivered").filter(|_| done),
        minutes: take("duration_min").filter(|_| done).and_then(|m| m.parse().ok()),
        scope: line(1).unwrap_or_default(),
        result: line(2).unwrap_or_default(),
        path: path.into(),
    })
}

fn render(t: &Ticket) -> String {
    let mut out = format!(
        "---\nid: {}\nuid: {}\nstatus: {}\nproject: {}\ncreated: {}\nupdated: {}\n",
        t.id,
        t.uid,
        t.status.name(),
        t.project,
        t.created,
        t.updated
    );
    if let Some(delivered) = &t.delivered {
        out += &format!("delivered: {delivered}\n");
    }
    if let Some(minutes) = t.minutes {
        out += &format!("duration_min: {minutes}\n");
    }
    out += &format!("tags: [ticket]\n---\n# {}\n\n**Scope:** {}\n", t.title, t.scope);
    if !t.result.is_empty() {
        let label = if t.status == Status::Cancelled { "Reason" } else { "Solution" };
        out += &format!("\n**{label}:** {}\n", t.result);
    }
    out
}

/// Every ticket, or those of a project; the newest first. A note that cannot be read is skipped.
pub fn list(folder: &Path, project: Option<&str>) -> Vec<Ticket> {
    let notes = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    let mut out: Vec<Ticket> = notes
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .filter_map(|p| parse(&fs::read_to_string(&p).ok()?, &p))
        .filter(|t| project.is_none_or(|p| t.project == p))
        .collect();
    out.sort_by_key(|t| std::cmp::Reverse(t.id));
    out
}

fn next_number(folder: &Path) -> u32 {
    list(folder, None).first().map_or(1, |t| t.id + 1)
}

/// Writes the note, with its uid, where its number and title say.
pub fn save(folder: &Path, mut t: Ticket) -> io::Result<Ticket> {
    t.path = folder.join(name_of(t.id, &t.title));
    files::write(&t.path, render(&t))?;
    Ok(t)
}

pub fn open(folder: &Path, title: &str, scope: &str, project: &str) -> io::Result<Ticket> {
    let now = now();
    save(
        folder,
        Ticket {
            id: next_number(folder),
            uid: uuid::Uuid::new_v4().to_string(),
            title: one_line(title),
            project: project.into(),
            created: now.clone(),
            updated: now,
            scope: one_line(scope),
            ..Ticket::default()
        },
    )
}

/// Changes the ticket `id`; a new title renames its note. `None`: there is no such ticket.
pub fn update(folder: &Path, id: u32, change: Change) -> io::Result<Option<Ticket>> {
    let Some(old) = list(folder, None).into_iter().find(|t| t.id == id) else { return Ok(None) };
    let mut t = old.clone();
    t.updated = now();
    t.title = change.title.map(|s| one_line(&s)).filter(|s| !s.is_empty()).unwrap_or(t.title);
    t.scope = change.scope.map_or(t.scope, |s| one_line(&s));
    t.status = change.status.unwrap_or(t.status);
    // Going back to open drops the old solution, unless a new one is given.
    let kept = if change.status == Some(Status::Open) { String::new() } else { t.result };
    t.result = change.result.map_or(kept, |s| one_line(&s));
    // Stamped once, when it becomes done; leaving that state clears it.
    if t.status != Status::Done {
        (t.delivered, t.minutes) = (None, None);
    } else if old.status != Status::Done || t.delivered.is_none() {
        let took = parse_when(&t.created).zip(parse_when(&t.updated)).map(|(a, b)| (b - a).num_minutes().max(0));
        (t.delivered, t.minutes) = (Some(t.updated.clone()), took);
    }
    moved(folder, &old.path, t).map(Some)
}

/// The next free number, for when two computers picked the same one.
pub fn renumber(folder: &Path, mut t: Ticket) -> io::Result<Ticket> {
    let old = t.path.clone();
    t.id = next_number(folder);
    moved(folder, &old, t)
}

fn moved(folder: &Path, old: &Path, t: Ticket) -> io::Result<Ticket> {
    let t = save(folder, t)?;
    if t.path != old {
        fs::remove_file(old)?;
    }
    Ok(t)
}

pub const TICKETS_PROMPT: &str = "Demand tickets: the user keeps a record of demands as tickets (tools mcp__tickets__*), stored by phx as Markdown notes and saved in the sync database. \
When the user asks for a concrete piece of work (a fix, a feature, a change, an investigation with a deliverable), \
first call ticket_list to see whether an open ticket already covers it; if none does, call ticket_open once, \
with a short title and the scope in one or two sentences. Plain questions, explanations and chit-chat get no ticket. \
When the work is done, call ticket_status with status 'done' and the solution in one sentence (what was changed and where). \
If the user drops the demand, use 'cancelled' with the reason. If it is blocked or partly done, leave it 'open'. \
The ticket is the only record of the demand: do not write other notes, logs or summaries about it (phx memory, when present, is separate and still applies).";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ticket_lives_in_its_note() {
        let dir = tempfile::tempdir().unwrap();
        let made = open(dir.path(), "Fix: the \"login\"\n now", "a\n\nb", "api").unwrap();
        assert_eq!(paths::base_name(&made.path), "T-0001 Fix the login now.md");
        assert_eq!((made.title.as_str(), made.scope.as_str()), ("Fix: the \"login\" now", "a b"));
        assert_eq!(list(dir.path(), Some("api")), [made]);
        assert!(list(dir.path(), Some("other")).is_empty());
    }

    #[test]
    fn done_is_stamped_once_and_cleared_by_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        open(d, "one", "s", "p").unwrap();
        let status = |s, result: Option<&str>| {
            update(d, 1, Change { status: Some(s), result: result.map(Into::into), ..Change::default() })
                .unwrap()
                .unwrap()
        };
        let done = status(Status::Done, Some("fixed"));
        assert_eq!((done.result.as_str(), done.minutes), ("fixed", Some(0)));
        assert_eq!(done, list(d, None)[0], "what was written is what is read");
        let open = status(Status::Open, None);
        assert_eq!((open.result.as_str(), open.minutes, open.delivered), ("", None, None));
        assert!(fs::read_to_string(&status(Status::Cancelled, Some("no")).path).unwrap().contains("**Reason:** no"));
        assert!(update(d, 9, Change::default()).unwrap().is_none());
    }

    #[test]
    fn a_new_title_and_a_new_number_move_the_note() {
        let dir = tempfile::tempdir().unwrap();
        let first = open(dir.path(), "one", "", "p").unwrap();
        let renamed =
            update(dir.path(), 1, Change { title: Some("two".into()), ..Change::default() }).unwrap().unwrap();
        assert_eq!((renamed.title.as_str(), &renamed.uid), ("two", &first.uid));
        let moved = renumber(dir.path(), renamed).unwrap();
        assert_eq!(moved.id, 2);
        assert_eq!(list(dir.path(), None), [moved]);
    }

    #[test]
    fn old_notes_are_read() {
        let old = "---\nid: 7\nstatus: whatever\ncreated: 2026-12-11\n---\n# T\n\n**Scope:** \n\n**Solution:** s\n";
        let t = parse(old, Path::new("/x/T-0007 T.md")).unwrap();
        assert_eq!((t.uid.as_str(), t.status, t.updated.as_str()), ("note:T-0007 T.md", Status::Open, "2026-12-11"));
        assert_eq!((t.scope.as_str(), t.result.as_str()), ("", "s"));
        assert!(parse("# no header", Path::new("x")).is_none());
    }

    #[test]
    fn times_for_the_screen() {
        assert_eq!([45, 60, 190, 2 * 1440 + 245].map(duration), ["45 min", "1 h", "3 h 10 min", "2 d 4 h"]);
        assert_eq!((short_when("not a date").as_str(), short_when("2026-12-11").len()), ("not a date", 5));
        let took = |m| Ticket { status: Status::Done, minutes: Some(m), ..Ticket::default() };
        let s = stats(&[took(10), took(20), took(60), took(30), Ticket::default()]);
        assert_eq!(s, Stats { delivered: 4, average: Some(30), median: Some(25) });
    }
}
