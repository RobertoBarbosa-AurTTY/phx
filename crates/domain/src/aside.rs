//! A casual question that sees the conversation and then leaves it.
//!
//! It is sent on the live session, so the prompt cache still hits. Before the first one the session file is copied; the
//! next message of the work stops the process and puts the copy back, so the resumed session never holds the asides.
//! Rewriting a line in the middle would bust the cache; restoring a prefix does not.
use crate::state::{Block, Blocks};
use phx_base::{files, paths};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// One line, so it survives inside a JSONL record and can be found again.
pub const ASIDE_MARK: &str = "[Side question, outside the focus of this conversation. Answer from what the conversation already knows. You may look at files if needed, but do not edit anything or change the direction of the work.]";

pub fn with_aside(text: &str) -> String {
    format!("{ASIDE_MARK}\n\n{text}")
}

/// The question without its mark; `None` when it is not an aside.
pub fn peel_aside(text: &str) -> Option<&str> {
    text.strip_prefix(ASIDE_MARK)?.strip_prefix("\n\n")
}

fn is_aside(block: &Block) -> bool {
    matches!(block, Block::User(b) if b.aside || peel_aside(&b.text).is_some())
}

pub fn has_asides(blocks: &Blocks) -> bool {
    blocks.iter().any(|b| is_aside(b))
}

/// Drops every aside and what followed it, up to the next message of the work.
pub fn without_asides(blocks: &Blocks) -> Blocks {
    let mut skipping = false;
    let keep = |b: &&std::sync::Arc<Block>| {
        if matches!(&***b, Block::User(_)) {
            skipping = is_aside(b);
        }
        !skipping
    };
    blocks.iter().filter(keep).cloned().collect()
}

/// Outside the folders of projects, so it is not taken for a conversation.
pub fn backup_path(session_id: &str) -> PathBuf {
    paths::config().join("focus").join(format!("{session_id}.jsonl"))
}

/// Copies the session as it is now, once: a later aside must not move the cut. A last line still being written stays out.
pub fn snapshot(file: &Path, backup: &Path) -> io::Result<()> {
    let Ok(content) = fs::read(file) else { return Ok(()) }; // no session yet
    if mark_offset(&content).is_some() {
        return Ok(());
    }
    let whole = content.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    if whole == 0 { Ok(()) } else { files::write_private(backup, &content[..whole]) }
}

fn user_line(line: &[u8]) -> Option<String> {
    let line = String::from_utf8_lossy(line);
    line.contains("\"type\":\"user\"").then(|| line.into_owned())
}

/// Where the first message with the mark starts.
fn mark_offset(content: &[u8]) -> Option<usize> {
    let mut at = 0;
    for line in content.split_inclusive(|b| *b == b'\n') {
        if user_line(line).is_some_and(|l| l.contains(ASIDE_MARK)) {
            return Some(at);
        }
        at += line.len();
    }
    None
}

/// Puts the session back to the last message of the work. False when it had only asides, and there is nothing to resume.
pub fn restore(file: &Path, backup: &Path) -> io::Result<bool> {
    if let Ok(copy) = fs::read(backup) {
        files::write(file, copy)?;
        fs::remove_file(backup)?;
        return Ok(true);
    }
    // The copy was lost: the cut is the mark itself.
    let content = fs::read(file)?;
    let Some(at) = mark_offset(&content) else { return Ok(true) };
    let head = &content[..at];
    let worked = head.split(|b| *b == b'\n').filter_map(user_line).any(|l| !l.contains("tool_result"));
    if worked {
        files::write(file, head)?
    } else {
        fs::remove_file(file)?
    }
    Ok(worked)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOCUS: &str = "{\"type\":\"user\",\"message\":{\"content\":\"focus\"}}\n";
    fn aside() -> String {
        format!(
            "{{\"type\":\"user\",\"message\":{{\"content\":\"{ASIDE_MARK} question\"}}}}\n{{\"type\":\"assistant\"}}\n"
        )
    }
    fn session(content: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (file, backup) = (dir.path().join("session.jsonl"), dir.path().join("copy.jsonl"));
        fs::write(&file, content).unwrap();
        (dir, file, backup)
    }

    #[test]
    fn the_mark_round_trips() {
        assert_eq!(peel_aside(&with_aside("what is the shortcut?")), Some("what is the shortcut?"));
        assert_eq!(peel_aside("follow the plan"), None);
    }

    #[test]
    fn a_second_aside_does_not_move_the_cut() {
        let (_dir, file, backup) = session(FOCUS);
        snapshot(&file, &backup).unwrap();
        fs::write(&file, format!("{FOCUS}{}", aside())).unwrap();
        snapshot(&file, &backup).unwrap();
        assert!(restore(&file, &backup).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), FOCUS);
        assert!(!backup.exists());
    }

    #[test]
    fn without_a_copy_the_cut_is_the_first_aside() {
        let (_dir, file, backup) = session(&format!("{FOCUS}{}", aside()));
        assert!(restore(&file, &backup).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), FOCUS);
    }

    #[test]
    fn a_session_that_is_only_an_aside_is_not_resumed() {
        let (_dir, file, backup) = session(&aside());
        assert!(!restore(&file, &backup).unwrap());
        assert!(!file.exists());
    }

    #[test]
    fn a_line_still_being_written_is_not_copied() {
        let (_dir, file, backup) = session("{\"type\":\"user\"}\n{\"type\":\"assista");
        snapshot(&file, &backup).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), "{\"type\":\"user\"}\n");
    }
}
