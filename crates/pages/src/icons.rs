//! The logos of the architecture page. Each is downloaded once and kept on this computer, never in the repository: they
//! belong to their brands.
use crate::python;
use phx_base::{paths, shell};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

const SCRIPT: &str = include_str!("../../../python/fetch_icons.py");
const TYPES: [(&str, &str); 5] = [
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("webp", "image/webp"),
    ("jpg", "image/jpeg"),
    ("ico", "image/x-icon"),
];

/// `nextjs`, `lucide/user`, as `ICON` in `ui/src/lib/architecture.ts`: nothing that could be a path or an option.
fn is_name(name: &str) -> bool {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\A[a-z0-9][a-z0-9.-]{0,60}(/[A-Za-z0-9-]{1,60})?\z").expect("a constant pattern")
    });
    NAME.is_match(name)
}

fn kept(folder: &Path, name: &str) -> Option<(PathBuf, &'static str)> {
    TYPES.iter().map(|(ext, mime)| (folder.join(format!("{name}.{ext}")), *mime)).find(|(f, _)| f.exists())
}

/// The picture and its type. `dark`: the version for dark grounds, when there is one.
pub async fn icon(name: &str, dark: bool) -> Option<(Vec<u8>, &'static str)> {
    let folder = paths::state().join("logos");
    let mut found = if is_name(name) { fetch(&folder, name, dark).await } else { return None };
    if found.is_none() {
        found = fetch(&folder, "lucide/box", dark).await;
    }
    let (file, mime) = found?;
    Some((std::fs::read(file).ok()?, mime))
}

async fn fetch(folder: &Path, icon: &str, dark: bool) -> Option<(PathBuf, &'static str)> {
    let name = icon.replace('/', "_");
    if kept(folder, &name).is_none() {
        let mut command = shell::command("python3");
        command.args(["-I", "-c", SCRIPT]).arg(folder).arg(format!("{name}:{icon}"));
        python::output(command, Duration::from_secs(30)).await.ok()?;
    }
    dark.then(|| kept(folder, &format!("{name}_dark"))).flatten().or_else(|| kept(folder, &name))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_name_is_never_a_path() {
        for good in ["nextjs", "lucide/user", "node.js", "lucide/ArrowUp"] {
            assert!(super::is_name(good), "{good}");
        }
        for bad in ["", "../x", "a/../b", "--help", "/etc/passwd", "a b", "A", "a/b/c", "x:y"] {
            assert!(!super::is_name(bad), "{bad}");
        }
    }
}
