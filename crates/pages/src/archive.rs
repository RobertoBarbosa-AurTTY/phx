//! Conversations put aside. Claude Code has no such thing, so phx keeps their ids: `{ "<id>": "<when>" }`.
use phx_base::{files, paths};
use serde_json::{Map, Value};
use std::io;
use std::path::{Path, PathBuf};

fn file() -> PathBuf {
    paths::state().join("archived.json")
}

pub fn read() -> Map<String, Value> {
    read_at(&file())
}

fn read_at(file: &Path) -> Map<String, Value> {
    match files::read_json(file) {
        Some(Value::Object(all)) => all,
        _ => Map::new(),
    }
}

pub fn set(id: &str, archived: bool) -> io::Result<()> {
    set_at(&file(), id, archived)
}

fn set_at(file: &Path, id: &str, archived: bool) -> io::Result<()> {
    let mut all = read_at(file);
    if archived == all.contains_key(id) {
        return Ok(());
    }
    if archived {
        all.insert(id.into(), chrono::Utc::now().to_rfc3339().into());
    } else {
        all.remove(id);
    }
    files::write(file, serde_json::to_vec_pretty(&all)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_and_brings_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("archived.json");
        set_at(&file, "a", false).unwrap();
        assert!(!file.exists());
        set_at(&file, "a", true).unwrap();
        set_at(&file, "b", true).unwrap();
        set_at(&file, "a", false).unwrap();
        assert_eq!(read_at(&file).keys().collect::<Vec<_>>(), ["b"]);
    }
}
