//! Work projects (`/work`): folders whose code must not leave the machine unmasked, so it is never handed to DeepSeek.
//! Kept per computer: the same project lives at another path on each one.
use phx_base::{files, paths};
use std::io;
use std::path::{Path, PathBuf};

fn file() -> PathBuf {
    paths::state().join("work.json")
}

fn load(file: &Path) -> Vec<PathBuf> {
    files::read_json(file).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

/// Whether `cwd` is a marked folder or is inside one.
pub fn is_work(cwd: &Path) -> bool {
    load(&file()).iter().any(|p| cwd.starts_with(p))
}

pub fn set_work(cwd: &Path, on: bool) -> io::Result<()> {
    set(&file(), cwd, on)
}

fn set(file: &Path, cwd: &Path, on: bool) -> io::Result<()> {
    let mut marked = load(file);
    marked.retain(|p| p != cwd);
    if on {
        marked.push(cwd.into());
    }
    marked.sort();
    files::write(file, serde_json::to_string_pretty(&marked)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marked_folder_covers_its_subfolders_not_its_neighbours() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("work.json");
        let is = |p: &str| load(&file).iter().any(|m| Path::new(p).starts_with(m));
        set(&file, Path::new("/w/erp"), true).unwrap();
        assert!(is("/w/erp") && is("/w/erp/api") && !is("/w/erp-novo"));
        set(&file, Path::new("/w/erp"), false).unwrap();
        assert!(!is("/w/erp"));
    }
}
