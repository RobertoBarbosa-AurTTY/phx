//! Ties the two layers: an attack knows a route of the running copy, the person who fixes it needs a file and a line. This
//! finds the line of the code that declares the route. It is a text search, not a parser: a route put together from pieces is
//! not found, and then nothing is said, instead of a guess.
use crate::scanners::{Context, mask_secret};
use regex::Regex;
use serde::Serialize;
use std::path::{Path, PathBuf};

const CODE: [&str; 18] = [
    "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "rb", "php", "go", "rs", "java", "kt", "cs", "ex", "exs", "scala",
    "vue",
];
const SKIPPED: [&str; 9] =
    ["node_modules", "target", "dist", "build", "vendor", "venv", "coverage", "__pycache__", "tests"];
const MAX_FILES: usize = 20_000;
const MAX_BYTES: u64 = 512 * 1024;
const AROUND: usize = 2;

/// Where a route is declared.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Place {
    /// The route as it was asked for.
    pub path: String,
    /// Relative to the folder.
    pub file: String,
    pub line: u32,
    pub context: Context,
}

fn files(target: &Path) -> Vec<PathBuf> {
    if target.is_file() {
        return vec![target.to_path_buf()];
    }
    let (mut folders, mut found) = (vec![target.to_path_buf()], vec![]);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            // The type of the entry itself: a link is not followed, so the search does not leave the folder.
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
                folders.push(path);
            } else if kind.is_file()
                && path.extension().is_some_and(|e| CODE.iter().any(|c| e == *c))
                && !name.contains(".test.")
                && !name.contains(".spec.")
                && entry.metadata().is_ok_and(|m| m.len() <= MAX_BYTES)
            {
                found.push(path);
                if found.len() == MAX_FILES {
                    return found;
                }
            }
        }
    }
    found.sort();
    found
}

/// Whether a piece of the path is a value (an id), which the code writes as a parameter.
fn is_value(piece: &str) -> bool {
    piece.chars().all(|c| c.is_ascii_digit())
        || (piece.len() >= 16 && piece.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
}

/// One expression per way of writing the route, the whole path first: a router mounted on `/api` declares only the rest.
fn patterns(path: &str) -> Vec<Regex> {
    let clean = path.split(['?', '#']).next().unwrap_or_default();
    let pieces: Vec<&str> = clean.split('/').filter(|p| !p.is_empty()).collect();
    (0..pieces.len())
        .filter(|&from| pieces[from..].iter().any(|p| !is_value(p)) && !is_value(pieces[from]))
        .filter_map(|from| {
            let route: String = pieces[from..]
                .iter()
                .map(|p| if is_value(p) { r#"/[^/"'`\s$]+"#.to_string() } else { format!("/{}", regex::escape(p)) })
                .collect();
            Regex::new(&format!(r#"["'`^]{route}/?["'`?$]"#)).ok()
        })
        .collect()
}

/// A line that calls the route instead of declaring it.
fn calls(line: &str) -> bool {
    ["fetch(", "axios", "href", "http://", "https://", "action="].iter().any(|c| line.contains(c))
}

/// Finds where each route is declared under `target` (a folder or one file). A route that is not found is left out.
pub fn locate(target: &Path, paths: &[String]) -> Vec<Place> {
    if crate::audit::confine(target).is_err() {
        return vec![];
    }
    let root = if target.is_file() { target.parent().unwrap_or(target) } else { target };
    let wanted: Vec<(&String, Vec<Regex>)> = paths.iter().map(|p| (p, patterns(p))).collect();
    // For each route, the best place so far and how much of the path was left out to find it.
    let mut best: Vec<Option<(usize, Place)>> = vec![None; wanted.len()];
    for file in files(target) {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        // In a regular expression the bars are escaped: `\/api\/orders`.
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate().filter(|(_, l)| l.contains('/') && !calls(l)) {
            let plain = line.replace("\\/", "/");
            for ((path, ways), best) in wanted.iter().zip(&mut best) {
                let Some(dropped) = ways.iter().position(|w| w.is_match(&plain)) else { continue };
                if best.as_ref().is_some_and(|(b, _)| *b <= dropped) {
                    continue;
                }
                let from = i.saturating_sub(AROUND);
                let around: Vec<String> = lines[from..(i + AROUND + 1).min(lines.len())]
                    .iter()
                    .map(|l| l.chars().take(240).collect())
                    .collect();
                let place = Place {
                    path: (*path).clone(),
                    file: file.strip_prefix(root).unwrap_or(&file).to_string_lossy().replace('\\', "/"),
                    line: i as u32 + 1,
                    context: Context {
                        from: from as u32 + 1,
                        lines: mask_secret(&around.join("\n")).split('\n').map(ToString::to_string).collect(),
                    },
                };
                *best = Some((dropped, place));
            }
        }
    }
    best.into_iter().flatten().map(|(_, place)| place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(code: &str, path: &str) -> Option<u32> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("app.ts"), code).unwrap();
        locate(dir.path(), &[path.to_string()]).first().map(|p| p.line)
    }

    #[test]
    fn a_route_is_found_however_it_is_written() {
        assert_eq!(found("x\nif (u.pathname === '/search') {", "/search?q=1"), Some(2));
        assert_eq!(found("app.get(\"/api/orders/:id\", h)", "/api/orders/1042"), Some(1));
        assert_eq!(found("@app.get('/api/orders/{id}')", "/api/orders/1042"), Some(1));
        assert_eq!(found("const m = p.match(/^\\/api\\/orders\\/(\\d+)$/)", "/api/orders/7"), Some(1));
        // Mounted on /api somewhere else.
        assert_eq!(found("router.get('/orders/:id', h)", "/api/orders/7"), Some(1));
    }

    #[test]
    fn what_calls_the_route_or_only_looks_like_it_is_not_its_place() {
        assert_eq!(found("fetch('/search')\napp.get('/search', h)", "/search"), Some(2));
        assert_eq!(found("app.get('/searching', h)", "/search"), None);
        assert_eq!(found("app.get('/', h)", "/"), None);
    }

    #[test]
    fn the_whole_path_wins_and_dependencies_are_not_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("node_modules")).unwrap();
        std::fs::write(dir.path().join("node_modules/x.js"), "get('/api/go')").unwrap();
        std::fs::write(dir.path().join("a.js"), "get('/go')").unwrap();
        std::fs::write(dir.path().join("b.js"), "\nget('/api/go')").unwrap();
        let places = locate(dir.path(), &["/api/go".into()]);
        assert_eq!((places.len(), places[0].file.as_str(), places[0].line), (1, "b.js", 2));
        // One file looks only at itself.
        assert_eq!(locate(&dir.path().join("a.js"), &["/api/go".into()])[0].file, "a.js");
    }
}
