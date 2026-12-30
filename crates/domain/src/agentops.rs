//! What agents did, one line per event: the source of the AgentOps tab, and all it knows. Nothing here is guessed: what a
//! program did not report is absent. Texts are masked and cut, as in the trace: this is not a copy of the conversation.
use crate::redact::redact;
use crate::session::AgentEnd;
use crate::state::TaskStatus;
use phx_base::{jsonl, paths, text};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

const KEPT: usize = 300;
/// How much of the history the tab gets.
const READ: usize = 5000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Epoch milliseconds.
    pub at: i64,
    /// The message of the user that led to it.
    pub run: String,
    /// The execution; empty for the conversation, which coordinates.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum What {
    /// An agent that was not known: its name is in `agent`, and it is of no run.
    Registered,
    /// A message of the user began to be answered.
    Run {
        project: String,
        title: String,
        provider: String,
        model: String,
    },
    /// A task of the list, whole, at each change. Its number is in `task`.
    Task {
        task: String,
        title: String,
        status: TaskStatus,
        needs: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
    },
    /// It left the list.
    Dropped {
        task: String,
    },
    /// phx did not let an agent start on it.
    Held {
        task: String,
        why: String,
    },
    /// With the id of one that ended: it works again.
    Started {
        /// The task it is for, when it was said.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task_number: Option<String>,
        name: String,
        task: String,
        /// Whose model does it.
        provider: String,
        /// None when the program does not say which.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
    Action {
        doing: String,
        actions: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens: Option<u64>,
    },
    /// Until the user allows it.
    Waiting {
        why: String,
    },
    Resumed,
    Ended {
        status: AgentEnd,
        /// phx stopped it: it worked for longer than these minutes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        report: Option<String>,
    },
    /// Its report came after its end.
    Reported {
        report: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens: Option<u64>,
    },
    /// What an answer used, of the conversation and its agents together: Claude Code does not tell them apart.
    Used {
        models: Vec<Use>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Use {
    pub model: String,
    /// Not served by the cache.
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    /// By the price list; none when it is not charged per use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usd: Option<f64>,
}

pub fn file() -> PathBuf {
    paths::state().join("agentops.jsonl")
}

/// As it may be kept: one line, masked and cut.
pub fn clean(s: &str, cwd: &Path) -> String {
    let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let masked = redact(&line, cwd, false).text;
    if masked.chars().count() > KEPT { format!("{}…", text::head(&masked, KEPT - 1)) } else { masked }
}

impl What {
    fn cleaned(self, cwd: &Path) -> Self {
        let clean = |s: String| clean(&s, cwd);
        match self {
            Self::Run { project, title, provider, model } => {
                Self::Run { project, title: clean(title), provider, model }
            }
            Self::Started { task_number, name, task, provider, model } => {
                Self::Started { task_number, name, task: clean(task), provider, model }
            }
            Self::Task { task, title, status, needs, owner } => {
                Self::Task { task, title: clean(title), status, needs, owner }
            }
            Self::Held { task, why } => Self::Held { task, why: clean(why) },
            Self::Action { doing, actions, tokens } => Self::Action { doing: clean(doing), actions, tokens },
            Self::Ended { status, limit, report } => Self::Ended { status, limit, report: report.map(clean) },
            Self::Reported { report, tokens } => Self::Reported { report: clean(report), tokens },
            Self::Registered | Self::Dropped { .. } | Self::Waiting { .. } | Self::Resumed | Self::Used { .. } => self,
        }
    }
}

/// Adds an event of the project in `cwd`.
pub fn record(file: &Path, event: Event, cwd: &Path) -> io::Result<()> {
    jsonl::append(file, &Event { what: event.what.cleaned(cwd), ..event })
}

/// The last events, the oldest first.
pub fn read(file: &Path) -> Vec<Event> {
    let bytes = std::fs::read(file).unwrap_or_default();
    let lines = bytes.rsplit(|b| *b == b'\n').filter_map(|line| serde_json::from_slice(line).ok());
    let mut events: Vec<Event> = lines.take(READ).collect();
    events.reverse();
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(at: i64, what: What) -> Event {
        Event { at, run: "r".into(), agent: "a".into(), what }
    }

    #[test]
    fn what_is_kept_is_masked_cut_and_read_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x/agentops.jsonl");
        let task = format!("mail  a@b.com {}", "x".repeat(400));
        let start =
            What::Started { task_number: None, name: "reader".into(), task, provider: "claude".into(), model: None };
        let end = What::Ended { status: AgentEnd::Error, limit: None, report: Some("c@d.com said\nno".into()) };
        for (at, what) in [(1, start), (2, What::Resumed), (3, end)] {
            record(&file, event(at, what), dir.path()).unwrap();
        }
        let events = read(&file);
        assert_eq!(events.iter().map(|e| e.at).collect::<Vec<_>>(), [1, 2, 3]);
        let What::Started { task, .. } = &events[0].what else { panic!("{events:?}") };
        assert!(task.starts_with("mail ‹EMAIL› xxx") && task.chars().count() == KEPT, "{task}");
        assert_eq!(
            events[2].what,
            What::Ended { status: AgentEnd::Error, limit: None, report: Some("‹EMAIL› said no".into()) }
        );
    }

    #[test]
    fn only_the_last_ones_and_never_a_broken_line() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("e.jsonl");
        assert!(read(&file).is_empty());
        let line = |at| serde_json::to_string(&event(at, What::Resumed)).unwrap() + "\n";
        let all: String = (0..READ as i64 + 5).map(line).collect();
        std::fs::write(&file, all + "{\"at\": 1, \"ru").unwrap();
        let events = read(&file);
        assert_eq!((events.len(), events[0].at), (READ, 5));
    }
}
