//! When a session of the free model gets big, every message resends all of it with no cache. The next one then starts a new
//! session with a short brief, made here from what is on screen: no turn is spent asking the model to summarize.
//! Claude and DeepSeek never roll: Claude Code compacts those itself.
use crate::aside::{peel_aside, without_asides};
use crate::reply::{one_line, peel_reply};
use crate::state::{Block, Tab, TaskStatus, ToolBlock};
use phx_base::format::compact;
use serde_json::Value;
use std::sync::Arc;

const BRIEF_CHARS: usize = 1_500;
const LIMIT: u64 = 40_000;

pub struct Roll {
    /// What the model gets.
    pub brief: String,
    /// What the chat shows.
    pub notice: String,
}

/// The blocks of the live session: the older ones already went into a brief.
fn live(tab: &Tab) -> &[Arc<Block>] {
    let folded = tab.folded_at.as_ref().and_then(|id| tab.blocks.iter().position(|b| b.id() == id));
    &tab.blocks[folded.map_or(0, |at| at + 1)..]
}

/// Tool results count: that is where the bulk is.
fn estimate(blocks: &[Arc<Block>]) -> u64 {
    let size = |b: &Arc<Block>| match &**b {
        Block::User(b) => b.text.len(),
        Block::Text(b) => b.text.len(),
        Block::Shell(b) => b.output.len().min(20_000),
        Block::Tool(b) => {
            let input: usize = b.input.values().map(|v| v.to_string().len()).sum();
            b.result.as_ref().map_or(0, String::len).min(100_000) + input.min(100_000)
        }
        _ => 0,
    };
    blocks.iter().map(size).sum::<usize>().div_ceil(4) as u64
}

/// `None` when the session should go on.
pub fn plan(tab: &Tab) -> Option<Roll> {
    if tab.session_id.is_none() || tab.permission.is_some() {
        return None;
    }
    let blocks = live(tab);
    let limit = LIMIT.min(tab.context_window / 2);
    let used = if tab.context_used > 0 { tab.context_used } else { estimate(blocks) };
    let asked = blocks.iter().filter(|b| matches!(&***b, Block::User(_))).count();
    if asked < 2 || used < limit {
        return None;
    }
    let brief = brief(tab, blocks)?;
    let (used, limit) = (compact(used), compact(limit));
    let notice = format!(
        "new session · the previous one was at ~{used} tokens (limit {limit}). The history above stays on screen; from here on the agent only gets this brief:\n\n{brief}"
    );
    Some(Roll { brief, notice })
}

fn plain(text: &str, max: usize) -> String {
    one_line(&text.replace(['#', '*', '`', '>', '|'], ""), max)
}

fn file_of(tool: &ToolBlock, tab: &Tab) -> Option<String> {
    let path =
        ["file_path", "path", "notebook_path"].iter().find_map(|k| tool.input.get(*k)).and_then(Value::as_str)?;
    (!path.is_empty()).then(|| phx_base::paths::relative_to(&tab.cwd, path.as_ref()))
}

/// Why it began, the last request, the last answer, the files and the open tasks.
fn brief(tab: &Tab, blocks: &[Arc<Block>]) -> Option<String> {
    let blocks = without_asides(&blocks.to_vec());
    let asked: Vec<String> = blocks
        .iter()
        .filter_map(|b| if let Block::User(b) = &**b { Some(b.text.as_str()) } else { None })
        .map(|t| plain(peel_reply(peel_aside(t).unwrap_or(t)).0, 140))
        .filter(|t| !t.is_empty())
        .collect();
    if asked.is_empty() && tab.folded_brief.is_none() {
        return None;
    }
    let mut lines =
        vec!["[Previous session ended due to size. Continue from this alone; do not rebuild the history.]".to_string()];
    if let Some(old) = &tab.folded_brief {
        lines.push(format!("Already agreed: {}", plain(old.split_once(']').map_or(old, |(_, rest)| rest), 220)));
    }
    if let (Some(first), Some(last)) = (asked.first(), asked.last()) {
        lines.push(format!("Goal: {first}"));
        if last != first {
            lines.push(format!("Latest request: {last}"));
        }
    }
    let answer = blocks.iter().rev().find_map(|b| match &**b {
        Block::Text(b) if !b.text.trim().is_empty() => Some(plain(&b.text, 360)),
        _ => None,
    });
    lines.extend(answer.map(|a| format!("State: {a}")));
    let mut files: Vec<String> = vec![];
    for file in blocks.iter().rev().filter_map(|b| if let Block::Tool(t) = &**b { file_of(t, tab) } else { None }) {
        if files.len() < 8 && !files.contains(&file) {
            files.insert(0, file);
        }
    }
    if !files.is_empty() {
        lines.push(format!("Files: {}", files.join(", ")));
    }
    let open = tab.tasks.iter().filter(|t| t.status != TaskStatus::Completed).take(5).map(|t| plain(&t.content, 90));
    let open: Vec<String> = open.filter(|t| !t.is_empty()).collect();
    if !open.is_empty() {
        lines.push(format!("Open tasks: {}", open.join("; ")));
    }
    let text = lines.join("\n");
    Some(match text.char_indices().nth(BRIEF_CHARS - 1) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Content, Input, SessionEvent};
    use crate::state::Task;
    use crate::tab::Sent;
    use crate::tab::tests::{delta, run, tab};

    fn ask(t: &mut Tab, text: &str) {
        t.send(Sent { text: text.into(), ..Sent::default() });
    }
    fn read(t: &mut Tab, id: &str, result: String) {
        let mut input = Input::new();
        input.insert("file_path".into(), "/work/a/src/prune.ts".into());
        let call = Content::ToolUse { id: id.into(), name: "Read".into(), input };
        run(
            t,
            [
                SessionEvent::Assistant { content: vec![call], streamed: true },
                SessionEvent::ToolResult { id: id.into(), text: result, is_error: false },
            ],
        );
    }
    fn session() -> Tab {
        let mut t = tab();
        t.session_id = Some("s".into());
        ask(&mut t, "I want the stable cache");
        read(&mut t, "r1", "HUGE ".repeat(20_000));
        read(&mut t, "r2", "HUGE ".repeat(20_000));
        run(&mut t, [delta("k", "The prefix is frozen.")]);
        ask(&mut t, "go ahead and test");
        t.tasks.push(Task { id: None, content: "run the tests".into(), status: TaskStatus::Pending });
        t
    }

    #[test]
    fn the_brief_has_what_matters_and_no_tool_output() {
        let roll = plan(&session()).unwrap();
        for part in [
            "Goal: I want the stable cache",
            "Latest request: go ahead and test",
            "State: The prefix",
            "Files: src/prune.ts",
            "Open tasks: run the tests",
        ] {
            assert!(roll.brief.contains(part), "{part}");
        }
        assert!(!roll.brief.contains("HUGE") && roll.notice.contains(&roll.brief));
        let mut long = session();
        ask(&mut long, &"é".repeat(5000));
        assert!(plan(&long).unwrap().brief.chars().count() <= BRIEF_CHARS);
    }

    #[test]
    fn a_small_new_or_waiting_session_goes_on() {
        let mut small = session();
        small.context_used = 20_000;
        assert!(plan(&small).is_none());
        small.context_used = 40_000;
        assert!(plan(&small).is_some());
        let mut new = session();
        new.session_id = None;
        assert!(plan(&new).is_none());
        let mut folded = session();
        folded.folded_at = Some("r2".into());
        assert!(plan(&folded).is_none(), "what was already folded does not count");
    }
}
