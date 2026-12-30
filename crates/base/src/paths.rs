//! Where phx keeps its files. Whoever needs one of these folders asks here, so `XDG_*` works the same everywhere.
//! The folder is still called `phoenix-a`: it is shared with the TypeScript version, in the same formats.
use std::path::{Path, PathBuf};

const FOLDER: &str = "phoenix-a";

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

fn base(variable: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(variable) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home().join(fallback),
    }
    .join(FOLDER)
}

/// `~/.config/phoenix-a`: settings, keys, agents and flows.
pub fn config() -> PathBuf {
    base("XDG_CONFIG_HOME", ".config")
}

/// `~/.local/state/phoenix-a`: what this computer remembers (history, counters, logs).
pub fn state() -> PathBuf {
    base("XDG_STATE_HOME", ".local/state")
}

/// `~/.local/share/phoenix-a`: tickets, study, notes and memory.
pub fn data() -> PathBuf {
    base("XDG_DATA_HOME", ".local/share")
}

/// `~/.cache/phoenix-a`: what can be made again.
pub fn cache() -> PathBuf {
    base("XDG_CACHE_HOME", ".cache")
}

/// `~/.cache/deepseek`: written by the deepseek MCP, read by the panels.
pub fn deepseek() -> PathBuf {
    home().join(".cache/deepseek")
}

/// This program. After an update Linux says that the file which started is deleted: what matters is the new one.
pub fn program() -> PathBuf {
    let path = std::env::current_exe().unwrap_or_else(|_| "phx".into());
    match path.to_str().and_then(|p| p.strip_suffix(" (deleted)")) {
        Some(path) => path.into(),
        None => path,
    }
}

/// `~` and `~/x` to an absolute path; anything else as it is.
pub fn expand_home(path: &str) -> PathBuf {
    match path.strip_prefix('~') {
        Some("") => home(),
        Some(rest) if rest.starts_with('/') => home().join(&rest[1..]),
        _ => PathBuf::from(path),
    }
}

/// `/home/me/x` to `~/x`, for what is shown.
pub fn tilde(path: &Path) -> String {
    match path.strip_prefix(home()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Joins and removes `.` and `..` without touching the disk.
pub fn resolve(base: &Path, path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in base.join(path).components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// `path` as seen from `cwd`; the whole path when it is outside.
pub fn relative_to(cwd: &Path, path: &Path) -> String {
    let seen = path.strip_prefix(cwd).unwrap_or(path).display().to_string();
    // One way of writing them for the page, the models and git, which take `/` on Windows too.
    if cfg!(windows) { seen.replace('\\', "/") } else { seen }
}

/// The last part of a folder, which names its project.
pub fn base_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_without_leaving_dots() {
        assert_eq!(resolve(Path::new("/a/b"), Path::new("../c/./d")), PathBuf::from("/a/c/d"));
        assert_eq!(resolve(Path::new("/a"), Path::new("/etc")), PathBuf::from("/etc"));
        assert_eq!(resolve(Path::new("/"), Path::new("../../x")), PathBuf::from("/x"));
    }

    #[test]
    fn tilde_and_back() {
        let path = home().join("x/y");
        assert_eq!(tilde(&path), "~/x/y");
        assert_eq!(expand_home("~/x/y"), path);
        assert_eq!(expand_home("~other"), PathBuf::from("~other"));
    }
}
