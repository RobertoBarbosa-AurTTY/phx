//! Agents that were cut short: phx closed, or their conversation was stopped, before they ended. One file for each, so that
//! two phx never write over each other. What is here is only what phx needs to go on with them, masked and cut as in
//! AgentOps; what an agent read and said stays where Claude Code keeps it, and is not copied.
use crate::agentops::clean;
use crate::history;
use crate::state::{Task, TaskStatus};
use phx_base::{files, paths};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// One that works is written again more often than this. Older than that, the phx that followed it is gone.
const SILENT_MS: i64 = 60_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unfinished {
    pub id: String,
    /// The conversation that started it: only there it can go on.
    pub session: String,
    pub cwd: PathBuf,
    /// The request it is part of, as in AgentOps.
    pub run: String,
    pub provider: String,
    pub name: String,
    pub task: String,
    /// The last thing it did.
    pub doing: String,
    pub actions: u64,
    /// The time it worked, which goes on counting.
    pub worked_ms: u64,
    /// How many minutes it may work; none for one that is not of the team.
    pub minutes: Option<u32>,
    /// How many times agents failed at its task.
    pub failed: u32,
    /// The list of tasks of the conversation.
    pub tasks: Vec<Listed>,
    /// A phx follows it, and wrote this at `at`.
    pub live: bool,
    /// Epoch milliseconds.
    pub at: i64,
}

/// A task as it is kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    pub id: Option<String>,
    pub content: String,
    pub status: TaskStatus,
    pub needs: Vec<String>,
    pub owner: Option<String>,
}

impl From<Task> for Listed {
    fn from(Task { id, content, status, needs, owner }: Task) -> Self {
        Self { id, content, status, needs, owner }
    }
}

impl From<Listed> for Task {
    fn from(Listed { id, content, status, needs, owner }: Listed) -> Self {
        Self { id, content, status, needs, owner }
    }
}

impl Unfinished {
    /// The name and the task, as the user reads them.
    pub fn title(&self) -> String {
        if self.task.is_empty() { self.name.clone() } else { format!("{} ({})", self.name, self.task) }
    }

    pub fn out_of_time(&self) -> bool {
        self.minutes.is_some_and(|m| self.worked_ms >= u64::from(m) * 60_000)
    }
}

fn folder() -> PathBuf {
    paths::state().join("unfinished-agents")
}

/// None for an id that is no file name.
fn file(folder: &Path, id: &str) -> Option<PathBuf> {
    history::safe(id).then(|| folder.join(format!("{id}.json")))
}

pub fn save(agent: &Unfinished) -> io::Result<()> {
    save_in(&folder(), agent)
}

fn save_in(folder: &Path, agent: &Unfinished) -> io::Result<()> {
    // Without a name for its file it is only not kept.
    let Some(file) = file(folder, &agent.id) else { return Ok(()) };
    let mask = |s: &str| clean(s, &agent.cwd);
    let mut kept = agent.clone();
    (kept.name, kept.task, kept.doing) = (mask(&kept.name), mask(&kept.task), mask(&kept.doing));
    for task in &mut kept.tasks {
        task.content = mask(&task.content);
        task.owner = task.owner.as_deref().map(mask);
    }
    files::write_private(&file, serde_json::to_vec_pretty(&kept)?)
}

pub fn get(id: &str) -> Option<Unfinished> {
    read(&file(&folder(), id)?)
}

fn read(file: &Path) -> Option<Unfinished> {
    serde_json::from_value(files::read_json(file)?).ok()
}

pub fn forget(id: &str) -> io::Result<()> {
    match file(&folder(), id).map(std::fs::remove_file) {
        Some(Err(e)) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Those that can go on, the first that stopped first. One whose conversation is gone, or that Claude Code did not keep,
/// is forgotten.
pub fn all(now: i64) -> Vec<Unfinished> {
    all_in(&folder(), now, |a| history::agent_file(&a.cwd, &a.session, &a.id).is_some())
}

fn all_in(folder: &Path, now: i64, kept: impl Fn(&Unfinished) -> bool) -> Vec<Unfinished> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    let mut found: Vec<Unfinished> = vec![];
    for file in entries.filter(|f| f.extension().is_some_and(|e| e == "json")) {
        let Some(agent) = read(&file) else { continue };
        if agent.live && now - agent.at < SILENT_MS {
            continue;
        }
        if kept(&agent) {
            found.push(agent);
        } else {
            // It comes to nothing: it is looked for again the next time.
            let _ = std::fs::remove_file(&file);
        }
    }
    found.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, live: bool, at: i64) -> Unfinished {
        Unfinished {
            id: id.into(),
            session: "s".into(),
            cwd: "/w".into(),
            run: "r".into(),
            provider: "claude".into(),
            name: "tester".into(),
            task: "#2 test it".into(),
            doing: "Running tests".into(),
            actions: 3,
            worked_ms: 60_000,
            minutes: Some(2),
            failed: 1,
            tasks: vec![],
            live,
            at,
        }
    }

    #[test]
    fn what_is_kept_is_masked_and_only_the_user_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let key = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789";
        let task = Listed {
            id: Some("2".into()),
            content: format!("send to a@b.com with {key}"),
            status: TaskStatus::InProgress,
            needs: vec!["1".into()],
            owner: Some("tester".into()),
        };
        let given = Unfinished {
            task: format!("#2 use {key}"),
            doing: format!("curl -H 'x-api-key: {key}' {}", "x".repeat(900)),
            tasks: vec![task],
            ..agent("a1", false, 1)
        };
        save_in(dir.path(), &given).unwrap();
        let file = dir.path().join("a1.json");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains(key) && !text.contains("a@b.com") && text.len() < 1500, "{text}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let back = &all_in(dir.path(), 2, |_| true)[0];
        assert!(back.task.starts_with("#2 use ‹") && back.tasks[0].content.starts_with("send to ‹EMAIL›"), "{back:?}");
        assert_eq!((back.worked_ms, back.minutes, back.failed, back.tasks[0].needs.len()), (60_000, Some(2), 1, 1));
    }

    #[test]
    fn one_that_another_phx_follows_is_left_alone_until_that_one_is_silent() {
        let dir = tempfile::tempdir().unwrap();
        let ids = |now, kept: fn(&Unfinished) -> bool| -> Vec<String> {
            all_in(dir.path(), now, kept).into_iter().map(|a| a.id).collect()
        };
        for a in [agent("live", true, 100), agent("cut", false, 200), agent("../out", false, 1)] {
            save_in(dir.path(), &a).unwrap();
        }
        std::fs::write(dir.path().join("half.json"), "{\"id\"").unwrap();
        assert!(!dir.path().join("../out.json").exists(), "an id is never a way to another folder");
        assert_eq!(ids(100 + SILENT_MS - 1, |_| true), ["cut"]);
        assert_eq!(ids(100 + SILENT_MS, |_| true), ["live", "cut"]);
        // What Claude Code no longer has cannot go on; one at work may not have its file yet.
        assert!(ids(150, |_| false).is_empty());
        assert_eq!(ids(100 + SILENT_MS, |_| true), ["live"]);
    }

    #[test]
    fn the_time_it_worked_counts() {
        assert!(!agent("a", false, 0).out_of_time());
        assert!(Unfinished { worked_ms: 120_000, ..agent("a", false, 0) }.out_of_time());
        assert!(!Unfinished { worked_ms: 9_000_000, minutes: None, ..agent("a", false, 0) }.out_of_time());
    }
}
