//! phx's own copy of each conversation, both sides, so that listing, reopening and searching do not depend on the files of
//! Claude Code or Grok. Only what was said in phx is here, masked like the notes of `memory`, next to them.
use crate::memory::{self, Memory};
use crate::redact::redact;
use crate::state::{Role, Said};
use phx_base::files;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Head {
    /// Those of Grok carry `grok:`, as the tab's session does.
    pub id: String,
    pub cwd: PathBuf,
    /// The model of the last answer.
    #[serde(default)]
    pub model: String,
}

#[derive(Clone, Debug)]
pub struct Stored {
    pub head: Head,
    pub messages: Vec<Said>,
    pub file: PathBuf,
    pub modified: SystemTime,
}

impl Stored {
    /// The first thing the user asked, without what phx puts in front.
    pub fn title(&self) -> String {
        let first = self.messages.iter().find(|m| m.role == Role::User);
        first.map(|m| title_of(&m.text)).filter(|t| !t.is_empty()).unwrap_or_else(|| "(untitled)".into())
    }

    pub fn turns(&self) -> usize {
        self.messages.iter().filter(|m| m.role == Role::User).count()
    }

    /// Its note in the memory: it leaves with the conversation, or a new one would still be told of it.
    pub fn notes(&self) -> Vec<PathBuf> {
        let memory = Memory::of(&self.head.cwd);
        let suffix = memory::note_suffix(&self.head.id);
        memory.sessions().iter().filter(|n| n.ends_with(&suffix)).map(|n| memory.note_path(n)).collect()
    }
}

fn title_of(text: &str) -> String {
    let mut asked = text;
    if text.starts_with('[') {
        // A session continued after a roll opens with a summary: its goal is the real subject.
        let goal = text.lines().find_map(|l| l.strip_prefix("Goal: ").or_else(|| l.strip_prefix("Objetivo: ")));
        if let Some(goal) = goal {
            return goal.trim().into();
        }
        asked = text.rsplit_once("]\n\n").map_or(text, |(_, asked)| asked);
    }
    asked.trim().lines().next().unwrap_or_default().trim().into()
}

fn file_of(root: &Path, cwd: &Path, id: &str) -> PathBuf {
    let name: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    Memory::at(root, cwd).folder.join("conversas").join(format!("{name}.jsonl"))
}

fn read(file: &Path) -> Option<Arc<Stored>> {
    static CACHE: LazyLock<Mutex<HashMap<PathBuf, Arc<Stored>>>> = LazyLock::new(Default::default);
    let modified = fs::metadata(file).and_then(|m| m.modified()).ok()?;
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hit) = cache.get(file).filter(|s| s.modified == modified) {
        return Some(hit.clone());
    }
    let text = fs::read_to_string(file).ok()?;
    let mut lines = text.lines();
    let head = serde_json::from_str(lines.next()?).ok()?;
    let messages = lines.filter_map(|l| serde_json::from_str(l).ok()).collect();
    let stored = Arc::new(Stored { head, messages, file: file.into(), modified });
    cache.insert(file.into(), stored.clone());
    Some(stored)
}

pub fn load(cwd: &Path, id: &str) -> Option<Arc<Stored>> {
    read(&file_of(&memory::root(), cwd, id))
}

/// `b` begins with all that `a` has.
fn goes_on(a: &[Said], b: &[Said]) -> bool {
    a.len() <= b.len() && a.iter().zip(b).all(|(a, b)| a.role == b.role && a.text == b.text)
}

/// Writes the whole conversation. One that did not change is left alone, and keeps its place in the list.
pub fn save(head: &Head, messages: &[Said]) -> io::Result<()> {
    save_in(&memory::root(), head, messages)
}

fn save_in(root: &Path, head: &Head, messages: &[Said]) -> io::Result<()> {
    let file = file_of(root, &head.cwd, &head.id);
    let masked: Vec<Said> =
        messages.iter().map(|m| Said { text: redact(&m.text, &head.cwd, true).text, ..m.clone() }).collect();
    if read(&file).is_some_and(|old| old.messages.len() == masked.len() && goes_on(&old.messages, &masked)) {
        return Ok(());
    }
    let mut text = serde_json::to_string(head)? + "\n";
    for message in &masked {
        text += &(serde_json::to_string(message)? + "\n");
    }
    files::write(&file, text)
}

/// Drops `id` when `next` holds all of it: the same conversation, carried on under a new session.
pub fn supersede(cwd: &Path, id: &str, next: &str) -> io::Result<()> {
    supersede_in(&memory::root(), cwd, id, next)
}

fn supersede_in(root: &Path, cwd: &Path, id: &str, next: &str) -> io::Result<()> {
    match (read(&file_of(root, cwd, id)), read(&file_of(root, cwd, next))) {
        (Some(old), Some(new)) if old.file != new.file && goes_on(&old.messages, &new.messages) => {
            fs::remove_file(&old.file)
        }
        _ => Ok(()),
    }
}

/// Those of one folder, or of every one; the newest first.
pub fn all(cwd: Option<&Path>) -> Vec<Arc<Stored>> {
    all_in(&memory::root(), cwd)
}

fn all_in(root: &Path, cwd: Option<&Path>) -> Vec<Arc<Stored>> {
    let entries = |dir: PathBuf| fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let folders: Vec<PathBuf> =
        cwd.map_or_else(|| entries(root.into()).collect(), |cwd| vec![Memory::at(root, cwd).folder]);
    let files = folders.into_iter().flat_map(|f| entries(f.join("conversas")));
    let mut found: Vec<Arc<Stored>> =
        files.filter(|f| f.extension().is_some_and(|e| e == "jsonl")).filter_map(|f| read(&f)).collect();
    found.sort_by_key(|s| std::cmp::Reverse(s.modified));
    found
}

/// Lowercase and without accents, one character for each one, so that a position is the same in both.
fn fold(text: &str) -> Vec<char> {
    text.chars().map(|c| std::iter::once(c).nfd().next().unwrap_or(c).to_lowercase().next().unwrap_or(c)).collect()
}

/// Those whose messages or title have `query`, whatever the case and accents, with the text around the first match.
pub fn search(all: &[Arc<Stored>], query: &str) -> Vec<(Arc<Stored>, String)> {
    let wanted = fold(query.trim());
    if wanted.is_empty() {
        return vec![];
    }
    let find = |text: &str| fold(text).windows(wanted.len()).position(|w| w == wanted);
    let snippet = |text: &str, at: usize| {
        let from = at.saturating_sub(30);
        let around: String = text.chars().skip(from).take(at - from + wanted.len() + 60).collect();
        let line = around.split_whitespace().collect::<Vec<_>>().join(" ");
        format!("{}{line}…", if from > 0 { "…" } else { "" })
    };
    all.iter()
        .filter_map(|c| {
            let said = c.messages.iter().find_map(|m| find(&m.text).map(|at| snippet(&m.text, at)));
            Some((c.clone(), said.or_else(|| find(&c.title()).map(|_| String::new()))?))
        })
        .collect()
}

/// What a model is told of a conversation its own session does not have. It goes with a message, not with the system prompt:
/// that way it stays in the new session, also after phx is opened again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carried {
    /// The same conversation, which was with another program or whose session is gone.
    Same,
    /// The last one of the folder, for a conversation that begins.
    Previous,
}

pub fn carried_over(messages: &[Said], how: Carried) -> String {
    let (limit, tag, why) = match how {
        Carried::Same => (
            100_000,
            "conversation",
            "This conversation started earlier, with another model or session. phx kept it: go on from here, as the same conversation.",
        ),
        Carried::Previous => (
            20_000,
            "previous-conversation",
            "The last conversation in this folder, maybe with another model. If the user goes on with it, start from where it stopped, without asking what it was; if they ask for something else, leave it aside.",
        ),
    };
    let who = |m: &Said| if m.role == Role::User { "User" } else { "Assistant" };
    let text = messages.iter().map(|m| format!("{}: {}", who(m), m.text)).collect::<Vec<_>>().join("\n\n");
    let end = phx_base::text::tail(&text, limit);
    let cut = if end.len() < text.len() { "(the beginning was left out: memory_read has it)\n…" } else { "" };
    format!(
        "[{why} What the tools returned is not here: read the files again if you need them.]\n\n<{tag}>\n{cut}{end}\n</{tag}>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(role: Role, text: &str) -> Said {
        Said { role, text: text.into(), uuid: None }
    }
    fn head(id: &str) -> Head {
        Head { id: id.into(), cwd: "/w/a".into(), model: "m".into() }
    }

    #[test]
    fn kept_masked_and_carried_on_under_a_new_id() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let first = [said(Role::User, "write to a@b.com"), said(Role::Assistant, "done")];
        save_in(root, &head("one"), &first).unwrap();
        let kept = all_in(root, Some(Path::new("/w/a")));
        assert_eq!((kept.len(), kept[0].title().as_str(), kept[0].turns()), (1, "write to ‹EMAIL›", 1));
        assert!(all_in(root, Some(Path::new("/w/b"))).is_empty());
        save_in(root, &head("other"), &[said(Role::User, "else")]).unwrap();
        supersede_in(root, Path::new("/w/a"), "one", "other").unwrap();
        assert_eq!(all_in(root, None).len(), 2, "another conversation");
        let more = [first.to_vec(), vec![said(Role::User, "more")]].concat();
        save_in(root, &head("two"), &more).unwrap();
        supersede_in(root, Path::new("/w/a"), "one", "two").unwrap();
        let ids: Vec<String> = all_in(root, None).iter().map(|c| c.head.id.clone()).collect();
        assert!(ids.len() == 2 && !ids.contains(&"one".into()));
    }

    #[test]
    fn found_without_accents_or_case() {
        let dir = tempfile::tempdir().unwrap();
        save_in(dir.path(), &head("one"), &[said(Role::User, &format!("{} A Correção\nficou boa", "x ".repeat(40)))])
            .unwrap();
        let all = all_in(dir.path(), None);
        let hits = search(&all, "correcao FICOU");
        assert_eq!(hits.len(), 0, "the line break is not a space");
        let hits = search(&all, "CORRECAO");
        assert!(hits[0].1.starts_with('…') && hits[0].1.contains("A Correção ficou boa"));
        assert!(search(&all, " ").is_empty() && search(&all, "zzz").is_empty());
    }

    #[test]
    fn the_title_is_what_was_asked() {
        assert_eq!(title_of("[The user did x]\n\nfix it\nplease"), "fix it");
        assert_eq!(title_of("[Previous session ended]\nGoal: the cache\nState: x"), "the cache");
        assert_eq!(title_of("plain [a]\n\nb"), "plain [a]");
    }

    #[test]
    fn only_the_end_of_a_long_one_is_carried() {
        let long = [said(Role::User, "START"), said(Role::Assistant, &"x".repeat(50_000)), said(Role::User, "END")];
        let same = carried_over(&long, Carried::Same);
        assert!(same.contains("User: START") && same.contains("User: END\n</conversation>"));
        let previous = carried_over(&long, Carried::Previous);
        assert!(previous.contains("User: END") && !previous.contains("START") && previous.contains("left out"));
    }
}
