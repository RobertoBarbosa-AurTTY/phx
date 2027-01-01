//! The session files of Claude Code and Grok. They belong to those programs: phx reads them to reopen a conversation it
//! has no copy of, to go back to a prompt and to know whether a session can still be resumed.
use crate::conversations;
use crate::memory::dashed;
use crate::model::GROK_PREFIX;
use crate::state::{Role, Said, SavedUsage};
use phx_base::paths;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Where Claude Code keeps the sessions of a folder.
pub fn claude_folder(cwd: &Path) -> PathBuf {
    paths::home().join(".claude/projects").join(dashed(&cwd.to_string_lossy()))
}

/// An id becomes a file name: nothing but letters, digits, `-` and `_`.
pub(crate) fn safe(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn claude_file(cwd: &Path, id: &str) -> Option<PathBuf> {
    safe(id).then(|| claude_folder(cwd).join(format!("{id}.jsonl"))).filter(|f| f.exists())
}

/// What Claude Code kept of an agent of a session, which it goes on from.
pub fn agent_file(cwd: &Path, session: &str, agent: &str) -> Option<PathBuf> {
    let file = claude_folder(cwd).join(session).join("subagents").join(format!("agent-{agent}.jsonl"));
    (safe(session) && safe(agent) && file.exists()).then_some(file)
}

/// The folder of a Grok session, whichever directory it was started in.
pub fn grok_folder(id: &str) -> Option<PathBuf> {
    if !safe(id) {
        return None;
    }
    let started = fs::read_dir(paths::home().join(".grok/sessions")).ok()?;
    started.flatten().map(|cwd| cwd.path().join(id)).find(|dir| dir.join("chat_history.jsonl").exists())
}

/// What the programs keep of a session, for the trash.
pub fn session_files(cwd: &Path, id: &str) -> Vec<PathBuf> {
    match id.strip_prefix(GROK_PREFIX) {
        Some(grok) => grok_folder(grok).into_iter().collect(),
        None if safe(id) => {
            let folder = claude_folder(cwd);
            [folder.join(format!("{id}.jsonl")), folder.join(id)].into_iter().filter(|p| p.exists()).collect()
        }
        None => vec![],
    }
}

pub fn can_resume(cwd: &Path, id: &str) -> bool {
    match id.strip_prefix(GROK_PREFIX) {
        Some(grok) => grok_folder(grok).is_some(),
        None => claude_file(cwd, id).is_some(),
    }
}

/// The messages of a conversation: phx's copy first, the program's file only for one older than that copy.
pub fn messages(cwd: &Path, id: &str) -> Vec<Said> {
    if let Some(stored) = conversations::load(cwd, id) {
        return stored.messages.clone();
    }
    match id.strip_prefix(GROK_PREFIX) {
        Some(grok) => {
            grok_folder(grok).map(|d| grok_messages(&read(&d.join("chat_history.jsonl")))).unwrap_or_default()
        }
        None => claude_file(cwd, id).map(|f| claude_messages(&read(&f))).unwrap_or_default(),
    }
}

fn read(file: &Path) -> String {
    fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn entries(text: &str) -> impl Iterator<Item = Value> + '_ {
    text.lines().filter_map(|l| serde_json::from_str(l).ok())
}

/// The text of a content: tool calls, results and thinking are left out.
fn content_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => {
            let text = |p: &Value| (p["type"] == "text").then(|| p["text"].as_str().map(String::from)).flatten();
            parts.iter().filter_map(text).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    }
}

/// What Claude Code adds to the user's turn, not typed by the user.
fn injected(text: &str) -> bool {
    const TAGS: [&str; 5] = ["<command-", "<local-command", "<system-reminder", "<bash-", "<task-notification"];
    TAGS.iter().any(|t| text.starts_with(t)) || text.starts_with("[Request interrupted")
}

/// An answer comes in several lines: they are joined.
fn add(out: &mut Vec<Said>, role: Role, text: &str, uuid: Option<String>) {
    match out.last_mut() {
        Some(last) if role == Role::Assistant && last.role == Role::Assistant => last.text += &format!("\n\n{text}"),
        _ => out.push(Said { role, text: text.into(), uuid }),
    }
}

fn role_of(entry: &Value) -> Option<Role> {
    match entry["type"].as_str()? {
        "user" => Some(Role::User),
        "assistant" => Some(Role::Assistant),
        _ => None,
    }
}

fn claude_messages(text: &str) -> Vec<Said> {
    let mut out = vec![];
    for e in entries(text).filter(|e| e["isMeta"] != true && e["isSidechain"] != true) {
        let Some(role) = role_of(&e) else { continue };
        let text = content_text(&e["message"]["content"]);
        let text = text.trim();
        if text.is_empty() || (role == Role::User && injected(text)) {
            continue;
        }
        add(&mut out, role, text, e["uuid"].as_str().filter(|_| role == Role::User).map(Into::into));
    }
    out
}

/// What the user typed to Grok: without its wrapper and the instructions phx sends with the first message.
fn typed(text: &str) -> String {
    let inside = text.split_once("<user_query>").and_then(|(_, rest)| rest.split_once("</user_query>"));
    let mut query = inside.map_or("", |(query, _)| query).to_string();
    while let (Some(a), Some(b)) = (query.find("<agent_instructions>"), query.find("</agent_instructions>")) {
        if b < a {
            break;
        }
        query.replace_range(a..b + "</agent_instructions>".len(), "");
    }
    query.trim().into()
}

fn grok_messages(text: &str) -> Vec<Said> {
    let mut out = vec![];
    for e in entries(text).filter(|e| e["synthetic_reason"].as_str().is_none_or(str::is_empty)) {
        let Some(role) = role_of(&e) else { continue };
        let raw = content_text(&e["content"]);
        let text = if role == Role::User { typed(&raw) } else { raw.trim().into() };
        if !text.is_empty() {
            add(&mut out, role, &text, None);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rewind {
    /// Resume up to this answer.
    To(String),
    /// The message opened the conversation: a new one does the same.
    Start,
    /// It cannot be told: not saved, or compacted away.
    Unknown,
}

/// Where to go back to so that the message `uuid` is sent again: the last answer before it.
pub fn rewind_point(cwd: &Path, id: &str, uuid: &str) -> Rewind {
    claude_file(cwd, id).map_or(Rewind::Unknown, |f| rewind_in(&read(&f), uuid))
}

fn rewind_in(text: &str, uuid: &str) -> Rewind {
    let mut before: HashMap<String, (bool, Option<String>)> = HashMap::new();
    for e in entries(text).filter(|e| e["isSidechain"] != true) {
        let Some(id) = e["uuid"].as_str() else { continue };
        let mut parent = e["parentUuid"].as_str().map(String::from);
        if id != uuid {
            before.insert(id.into(), (e["type"] == "assistant", parent));
            continue;
        }
        if e["type"] != "user" {
            break;
        }
        // Each one is taken out as it is passed, so that a damaged file cannot send this around forever.
        while let Some((id, (answer, next))) = parent.and_then(|p| before.remove_entry(&p)) {
            if answer {
                return Rewind::To(id);
            }
            parent = next;
        }
        return if before.values().any(|(answer, _)| *answer) { Rewind::Unknown } else { Rewind::Start };
    }
    Rewind::Unknown
}

/// What a saved session of Claude Code had used. An answer is written once per content block with the same usage, so each
/// message counts once; subagents are left out.
pub fn saved_usage(cwd: &Path, id: &str) -> Option<SavedUsage> {
    claude_file(cwd, id).map(|f| usage_in(&read(&f)))
}

fn usage_in(text: &str) -> SavedUsage {
    let mut total = SavedUsage::default();
    let mut seen = HashSet::new();
    for e in entries(text).filter(|e| e["type"] == "assistant" && e["isSidechain"] != true) {
        let message = &e["message"];
        if !message["usage"].is_object() || message["id"].as_str().is_some_and(|id| !seen.insert(id.to_string())) {
            continue;
        }
        let n = |key: &str| message["usage"][key].as_u64().unwrap_or(0);
        let cached = n("cache_read_input_tokens");
        total.context_used = n("input_tokens") + cached + n("cache_creation_input_tokens");
        total.tokens_in += total.context_used;
        total.tokens_out += n("output_tokens");
        total.cache_read += cached;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(entries: &[Value]) -> String {
        entries.iter().map(|e| format!("{e}\n")).collect::<String>() + "{\"half"
    }

    #[test]
    fn what_was_said_to_claude() {
        let text = lines(&[
            json!({"type": "user", "uuid": "u1", "message": {"content": "hi"}}),
            json!({"type": "user", "message": {"content": "<system-reminder>x"}}),
            json!({"type": "user", "isMeta": true, "message": {"content": "meta"}}),
            json!({"type": "assistant", "message": {"content": [{"type": "thinking", "thinking": "h"}, {"type": "text", "text": "a"}]}}),
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "b"}]}}),
            json!({"type": "assistant", "isSidechain": true, "message": {"content": "sub"}}),
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "x"}]}}),
        ]);
        let user = Said { role: Role::User, text: "hi".into(), uuid: Some("u1".into()) };
        assert_eq!(claude_messages(&text), [user, Said { role: Role::Assistant, text: "a\n\nb".into(), uuid: None }]);
    }

    #[test]
    fn what_was_said_to_grok() {
        let user = "<user_query>\n<agent_instructions>be brief</agent_instructions>\nhi\n</user_query>";
        let text = lines(&[
            json!({"type": "user", "content": [{"type": "text", "text": user}]}),
            json!({"type": "user", "content": "its own note"}),
            json!({"type": "user", "synthetic_reason": "x", "content": "<user_query>no</user_query>"}),
            json!({"type": "assistant", "content": "a"}),
        ]);
        assert_eq!(grok_messages(&text).iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["hi", "a"]);
    }

    #[test]
    fn goes_back_to_the_answer_before_the_prompt() {
        let e = |kind: &str, id: &str, parent: Option<&str>| json!({"type": kind, "uuid": id, "parentUuid": parent});
        let text = lines(&[
            e("user", "q1", None),
            e("assistant", "a1", Some("q1")),
            e("attachment", "x", Some("a1")),
            e("user", "q2", Some("x")),
            e("user", "cut", None),
            e("user", "loop", Some("loop")),
        ]);
        assert_eq!(rewind_in(&text, "q2"), Rewind::To("a1".into()));
        assert_eq!(rewind_in(&text, "q1"), Rewind::Start);
        for id in ["cut", "gone", "a1", "loop"] {
            assert_eq!(rewind_in(&text, id), Rewind::Unknown, "{id}");
        }
    }

    #[test]
    fn each_answer_counts_once() {
        let answer = |id: &str| json!({"type": "assistant", "message": {"id": id, "usage": {"input_tokens": 1, "output_tokens": 2, "cache_read_input_tokens": 10}}});
        let used = usage_in(&lines(&[answer("a"), answer("a"), answer("b")]));
        assert_eq!((used.tokens_in, used.tokens_out, used.cache_read, used.context_used), (22, 4, 20, 11));
    }

    #[test]
    fn an_id_never_leaves_the_folder() {
        for id in ["../x", "a/b", "", "grok:../../x"] {
            assert!(session_files(Path::new("/"), id).is_empty() && !can_resume(Path::new("/"), id), "{id}");
        }
    }
}
