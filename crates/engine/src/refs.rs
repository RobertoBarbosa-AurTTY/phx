//! Places in the code named in a text, like `src/order.ts:42:13` in a stack trace.
use phx_base::paths;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq)]
pub struct SourceRef {
    pub path: PathBuf,
    pub line: usize,
    /// Where it is in the text, in bytes.
    pub start: usize,
    pub end: usize,
}

/// Those of files that exist, from `cwd`.
pub fn find(text: &str, cwd: &Path) -> Vec<SourceRef> {
    static REF: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:file://)?((?:/|\.{1,2}/)?(?:[\w@.+-]+/)*[\w@.+-]+\.(?:tsx|ts|mts|cts|jsx|json|js|mjs|cjs|sql|py|go|rs|c|h|java|rb|php|vue|sh|yml|yaml)):(\d+)(?::(\d+))?")
            .expect("a constant pattern")
    });
    let found = REF.captures_iter(text).filter_map(|m| {
        let whole = m.get(0)?;
        let path = paths::resolve(cwd, Path::new(&m[1]));
        let ours = !m[1].contains("node_modules") && path.is_file();
        ours.then_some(SourceRef { path, line: m[2].parse().ok()?, start: whole.start(), end: whole.end() })
    });
    found.collect()
}

/// `src/a.ts:42`, each one once.
pub fn listed(text: &str, cwd: &Path) -> Vec<String> {
    let mut all = vec![];
    for r in find(text, cwd) {
        let place = format!("{}:{}", paths::relative_to(cwd, &r.path), r.line);
        if !all.contains(&place) {
            all.push(place);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_that_exist() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src/node_modules")).unwrap();
        for f in ["src/a.tsx", "src/node_modules/b.js"] {
            std::fs::write(dir.path().join(f), "").unwrap();
        }
        let abs = dir.path().join("src/a.tsx").display().to_string();
        let text =
            format!("at f (src/a.tsx:4:2)\n at file://{abs}:9\n src/a.tsx:4 src/gone.ts:1 src/node_modules/b.js:3");
        assert_eq!(listed(&text, dir.path()), ["src/a.tsx:4", "src/a.tsx:9"]);
        let first = &find(&text, dir.path())[0];
        assert_eq!(&text[first.start..first.end], "src/a.tsx:4:2");
    }
}
