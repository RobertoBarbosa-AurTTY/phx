//! Files changed by the model's tools: the diff the chat shows, undoing a turn, and the one field of a call the user may edit.
use crate::session::Input;
use crate::state::{Block, Blocks, Diff, FileContent, ToolBlock};
use phx_base::{files, paths};
use serde_json::Value;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MAX_LINES: usize = 30;

fn str_of<'a>(input: &'a Input, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str)
}

fn lines(text: &str) -> Vec<String> {
    text.split('\n').map(Into::into).collect()
}

/// The diff of an Edit or Write. It must run before the tool does, while the file still holds the old text.
pub fn diff_of(cwd: &Path, tool: &str, input: &Input) -> Option<Diff> {
    let file = str_of(input, "file_path")?.to_string();
    let current =
        fs::read(paths::resolve(cwd, Path::new(&file))).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
    let whole = |text: &str| lines(text.strip_suffix('\n').unwrap_or(text));
    if tool == "Write" {
        let added = whole(str_of(input, "content")?);
        let removed = current.as_deref().map(whole).unwrap_or_default();
        return Some(limit(Diff { file, start_line: 1, removed, added, ..Diff::default() }));
    }
    if tool != "Edit" {
        return None;
    }
    let (old, new) = (str_of(input, "old_string")?, str_of(input, "new_string")?);
    let found = current.as_deref().filter(|_| !old.is_empty()).and_then(|text| Some((text, text.find(old)?)));
    let Some((text, at)) = found else {
        return Some(limit(Diff { file, start_line: 1, removed: lines(old), added: lines(new), ..Diff::default() }));
    };
    // Widened to whole lines, so it reads like a real diff.
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let old_end = at + old.len();
    let end = text[old_end..].find('\n').map_or(text.len(), |i| old_end + i);
    let removed = lines(&text[start..end]);
    let added = lines(&format!("{}{new}{}", &text[start..at], &text[old_end..end]));
    let start_line = text[..start].matches('\n').count() + 1;
    let line = |n: usize| text.split('\n').nth(n).map(Into::into);
    let before = start_line.checked_sub(2).and_then(line);
    let after = line(start_line - 1 + removed.len());
    Some(limit(Diff { file, start_line, before, removed, added, after, hidden: 0 }))
}

fn limit(mut d: Diff) -> Diff {
    let total = d.removed.len() + d.added.len();
    if total > MAX_LINES {
        d.removed.truncate(MAX_LINES / 2);
        d.added.truncate(MAX_LINES - d.removed.len());
        d.after = None;
        d.hidden = total - d.removed.len() - d.added.len();
    }
    d
}

/// The file a call writes to; `None` for tools that write none.
pub fn edited_path(cwd: &Path, tool: &str, input: &Input) -> Option<PathBuf> {
    if !matches!(tool, "Edit" | "Write" | "MultiEdit" | "NotebookEdit") {
        return None;
    }
    let path = str_of(input, "file_path").or_else(|| str_of(input, "notebook_path")).filter(|p| !p.is_empty())?;
    Some(paths::resolve(cwd, Path::new(path)))
}

/// An edit of an ordinary file of the project, which phx can undo: not through a link that leads out, nor in a hidden file or
/// folder, where what runs by itself is configured (`.git`, `.claude`, `.env`).
pub fn is_plain_edit(cwd: &Path, tool: &str, input: &Input) -> bool {
    let (Some(path), Ok(root)) = (edited_path(cwd, tool, input), cwd.canonicalize()) else { return false };
    if path.is_symlink() {
        return false;
    }
    let Some(there) = path.ancestors().find(|p| p.exists()) else { return false };
    let Ok(real) = there.canonicalize() else { return false };
    let rest = path.strip_prefix(there).unwrap_or(Path::new(""));
    real.join(rest)
        .strip_prefix(&root)
        .is_ok_and(|inside| inside.components().all(|c| !c.as_os_str().to_string_lossy().starts_with('.')))
}

/// `Ok(None)` only when there is no file: one that cannot be read must not look like one to delete on undo.
pub fn content_of(path: &Path) -> io::Result<FileContent> {
    match fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The answer that starts at `first`: its text and its tools. A team is drawn below the answer and does not cut it.
pub fn turn_blocks<'a>(blocks: &'a Blocks, first: &str) -> Vec<&'a Block> {
    let from = blocks.iter().map(|b| &**b).skip_while(|b| b.id() != first);
    from.filter(|b| !matches!(b, Block::Team(_))).take_while(|b| matches!(b, Block::Text(_) | Block::Tool(_))).collect()
}

#[derive(Debug, Default, PartialEq)]
pub struct Restored {
    /// Files put back, as the user sees them.
    pub files: Vec<String>,
    /// Files left alone, with the reason when writing failed.
    pub skipped: Vec<String>,
    /// Tools whose edit was undone.
    pub undone: Vec<String>,
}

/// Puts back the files of a turn, the newest edit first. One that changed again afterwards is left alone.
pub fn restore_turn(blocks: &Blocks, first: &str, cwd: &Path) -> Restored {
    restore(
        turn_blocks(blocks, first)
            .into_iter()
            .rev()
            .filter_map(|b| if let Block::Tool(t) = b { Some(t) } else { None }),
        cwd,
    )
}

fn restore<'a>(tools: impl Iterator<Item = &'a ToolBlock>, cwd: &Path) -> Restored {
    let mut out = Restored::default();
    for tool in tools.filter(|t| t.undoable()) {
        let Some(snapshot) = &tool.snapshot else { continue };
        let shown = paths::relative_to(cwd, &snapshot.path);
        if content_of(&snapshot.path).ok() != snapshot.after {
            out.skipped.push(shown);
            continue;
        }
        let done = match &snapshot.before {
            None => fs::remove_file(&snapshot.path),
            Some(before) => files::write(&snapshot.path, before),
        };
        match done {
            Err(e) => out.skipped.push(format!("{shown} ({e})")),
            Ok(()) => {
                out.undone.push(tool.id.clone());
                if !out.files.contains(&shown) {
                    out.files.push(shown);
                }
            }
        }
    }
    out
}

/// Which field of a call the user may edit; none: the whole input, as JSON.
fn editable_key(tool: &str) -> Option<&'static str> {
    match tool {
        "Bash" => Some("command"),
        "Edit" => Some("new_string"),
        "Write" => Some("content"),
        _ => None,
    }
}

pub fn editable_field(input: &Input, tool: &str) -> String {
    let field = editable_key(tool).and_then(|key| str_of(input, key));
    field.map_or_else(|| serde_json::to_string_pretty(input).unwrap_or_default(), Into::into)
}

/// The call with its field changed; `None` when the JSON is not valid.
pub fn with_edited_field(input: &Input, tool: &str, value: &str) -> Option<Input> {
    let Some(key) = editable_key(tool).filter(|key| str_of(input, key).is_some()) else {
        return serde_json::from_str(value).ok();
    };
    let mut input = input.clone();
    input.insert(key.into(), value.into());
    Some(input)
}

/// Writes the user's version of an edit that already ran. Only while its text is still in the file, and only once there:
/// anything else could overwrite the wrong place.
pub fn rewrite_edit(tool: &mut ToolBlock, cwd: &Path, text: &str) -> Result<(), String> {
    let path = edited_path(cwd, &tool.name, &tool.input).ok_or("This is not an edit of a file.")?;
    let shown = paths::relative_to(cwd, &path);
    let was = editable_field(&tool.input, &tool.name);
    let read = content_of(&path).map_err(|e| format!("could not read {shown}: {e}"))?;
    let now = read.ok_or_else(|| format!("{shown} no longer exists"))?;
    let now = String::from_utf8(now).map_err(|_| format!("{shown} is not text"))?;
    let next = if tool.name == "Write" && now == was {
        text.to_string()
    } else if tool.name == "Edit" && !was.is_empty() && now.matches(&was).count() == 1 {
        now.replacen(&was, text, 1)
    } else {
        return Err(format!("{shown} changed since this edit: not saved, so nothing is lost"));
    };
    files::write(&path, &next).map_err(|e| format!("could not save {shown}: {e}"))?;
    if let Some(input) = with_edited_field(&tool.input, &tool.name, text) {
        tool.input = input;
    }
    if let Some(diff) = &mut tool.diff {
        let whole = diff.added.join("\n");
        diff.added = lines(&if diff.hidden == 0 { whole.replacen(&was, text, 1) } else { text.into() });
    }
    if let Some(snapshot) = &mut tool.snapshot {
        snapshot.after = Some(Some(next.into_bytes()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Snapshot;
    use crate::state::ToolStatus;
    use serde_json::json;

    fn input(v: Value) -> Input {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn a_diff_is_widened_to_whole_lines() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a"), "one\ntwo words\nthree\n").unwrap();
        let edit = |old: &str| {
            let call = input(json!({"file_path": "a", "old_string": old, "new_string": "2\n2"}));
            diff_of(dir.path(), "Edit", &call).unwrap()
        };
        let d = edit("two");
        assert_eq!((d.start_line, d.before.as_deref(), d.after.as_deref()), (2, Some("one"), Some("three")));
        assert_eq!((d.removed, d.added), (vec!["two words".to_string()], vec!["2".to_string(), "2 words".into()]));
        assert_eq!(edit("one").before, None);
        assert_eq!(edit("gone").removed, ["gone"]);
    }

    #[test]
    fn a_long_write_is_cut_and_says_how_much() {
        let dir = tempfile::tempdir().unwrap();
        let d = diff_of(dir.path(), "Write", &input(json!({"file_path": "new", "content": "x\n".repeat(50)}))).unwrap();
        assert_eq!((d.removed.len(), d.added.len(), d.hidden), (0, 30, 20));
        assert!(diff_of(dir.path(), "Read", &input(json!({"file_path": "new"}))).is_none());
    }

    #[test]
    fn undo_puts_back_deletes_the_new_and_leaves_what_changed_since() {
        let dir = tempfile::tempdir().unwrap();
        let tool = |name: &str, before: Option<&str>, now: &str| {
            let path = dir.path().join(name);
            fs::write(&path, now).unwrap();
            ToolBlock {
                id: name.into(),
                name: "Edit".into(),
                input: Input::new(),
                status: ToolStatus::Ok,
                result: None,
                started_at: 0,
                duration_ms: None,
                diff: None,
                undone: false,
                judged: None,
                snapshot: Some(Snapshot {
                    path,
                    before: before.map(|b| b.into()),
                    after: Some(Some(b"after".to_vec())),
                }),
            }
        };
        let tools = [
            tool("edited", Some("before"), "after"),
            tool("made", None, "after"),
            tool("touched", Some("before"), "mine"),
        ];
        let r = restore(tools.iter(), dir.path());
        assert_eq!((r.files, r.skipped), (vec!["edited".to_string(), "made".into()], vec!["touched".to_string()]));
        assert_eq!(fs::read_to_string(dir.path().join("edited")).unwrap(), "before");
        assert!(!dir.path().join("made").exists());
        assert_eq!(fs::read_to_string(dir.path().join("touched")).unwrap(), "mine");
    }

    #[cfg(unix)]
    #[test]
    fn a_plain_edit_stays_in_the_project_and_out_of_what_is_hidden() {
        let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let cwd = dir.path();
        std::os::unix::fs::symlink(out.path(), cwd.join("link")).unwrap();
        fs::write(out.path().join("f"), "").unwrap();
        std::os::unix::fs::symlink(out.path().join("f"), cwd.join("file")).unwrap();
        let plain = |path: &str| is_plain_edit(cwd, "Write", &input(json!({ "file_path": path })));
        for good in ["a.rs", "new/folder/a.rs", "x/../a.rs"] {
            assert!(plain(good), "{good}");
        }
        for bad in [
            "../a",
            "/etc/hosts",
            ".env",
            ".git/hooks/pre-commit",
            "web/.claude/settings.json",
            "link/a",
            "link/new/a",
            "file",
        ] {
            assert!(!plain(bad), "{bad}");
        }
        assert!(!is_plain_edit(cwd, "Bash", &input(json!({ "command": "ls" }))));
    }

    #[test]
    fn an_edit_is_rewritten_only_where_it_still_is() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.rs");
        fs::write(&file, "let x = 2;\nlet y = 3;\n").unwrap();
        let mut tool = ToolBlock {
            id: "t".into(),
            name: "Edit".into(),
            input: input(json!({"file_path": "a.rs", "old_string": "1", "new_string": "2"})),
            status: ToolStatus::Ok,
            result: None,
            started_at: 0,
            duration_ms: None,
            diff: Some(Diff { file: "a.rs".into(), added: vec!["let x = 2;".into()], ..Diff::default() }),
            snapshot: None,
            undone: false,
            judged: None,
        };
        rewrite_edit(&mut tool, dir.path(), "42").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "let x = 42;\nlet y = 3;\n");
        assert_eq!(tool.diff.as_ref().unwrap().added, ["let x = 42;"]);
        fs::write(&file, "42 42").unwrap();
        assert!(rewrite_edit(&mut tool, dir.path(), "0").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "42 42");
    }

    #[test]
    fn the_field_the_user_may_edit() {
        let bash = input(json!({"command": "ls", "timeout": 1}));
        assert_eq!(editable_field(&bash, "Bash"), "ls");
        assert_eq!(with_edited_field(&bash, "Bash", "pwd").unwrap(), input(json!({"command": "pwd", "timeout": 1})));
        let other = input(json!({"a": 1}));
        assert_eq!(with_edited_field(&other, "X", &editable_field(&other, "X")).unwrap(), other);
        assert!(with_edited_field(&other, "X", "{").is_none());
    }
}
