//! What is different from the last commit, as git tells it.
use phx_base::shell;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(60);
/// More than this is not one change: a folder that should be ignored, most of the time.
const MOST: usize = 2000;
/// Bigger than this it was not written by hand.
const MAX_BYTES: u64 = 1024 * 1024;
/// What git compares with when nothing was committed yet.
const NOTHING: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    New,
    Changed,
    Renamed,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// From the folder that is checked, always with `/`.
    pub path: String,
    pub what: What,
    pub added: u32,
    pub removed: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub files: Vec<Change>,
    /// The lines that are new in each file.
    pub lines: BTreeMap<String, BTreeMap<u32, String>>,
    /// Of all that is different: another one means that something was edited since.
    pub mark: String,
}

async fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    // The settings of the repository may name programs to run: none of them is needed here.
    let all: Vec<&str> =
        ["-c", "core.fsmonitor=false", "-c", "core.quotepath=off"].iter().chain(args).copied().collect();
    shell::output("git", &all, Some(cwd), LIMIT).await
}

/// A file of the last commit, by its path from `cwd`.
pub async fn before(cwd: &Path, path: &str) -> Option<String> {
    git(cwd, &["show", &format!("HEAD:./{path}")]).await
}

/// All that is not committed in `cwd`.
pub async fn read(cwd: &Path) -> Result<Changes, String> {
    if git(cwd, &["rev-parse", "--show-prefix"]).await.is_none() {
        return Err(
            "CodeTrust compares with the last commit: this folder is not in a git repository, or git is not installed."
                .into(),
        );
    }
    let base = if git(cwd, &["rev-parse", "--verify", "--quiet", "HEAD"]).await.is_some() { "HEAD" } else { NOTHING };
    let args = [
        "diff",
        base,
        "--relative",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "-M",
        "-U0",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ];
    let failed = || "git did not tell what changed.".to_string();
    let diff = git(cwd, &args).await.ok_or_else(failed)?;
    let new = git(cwd, &["ls-files", "--others", "--exclude-standard", "-z"]).await.ok_or_else(failed)?;
    let cwd = cwd.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let mut changes = parse(&diff);
        let new: Vec<&str> = new.split('\0').filter(|p| !p.is_empty()).collect();
        if changes.files.len() + new.len() > MOST {
            return Err(format!("More than {MOST} files are different from the last commit. Commit them, or add to .gitignore what is not yours."));
        }
        for path in new {
            let lines: BTreeMap<u32, String> = content(&cwd, path)
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .map(|text| (1..).zip(text.lines().map(String::from)).collect())
                .unwrap_or_default();
            changes.files.push(Change { path: path.into(), what: What::New, added: lines.len() as u32, removed: 0 });
            changes.lines.insert(path.into(), lines);
        }
        changes.files.sort_by(|a, b| a.path.cmp(&b.path));
        changes.mark = mark(&cwd, &changes.files);
        Ok(changes)
    })
    .await
    .map_err(|e| format!("Could not read the changes: {e}"))?
}

/// Never through a link, which may point outside the project.
pub fn content(cwd: &Path, path: &str) -> Option<Vec<u8>> {
    let file = cwd.join(path);
    let about = std::fs::symlink_metadata(&file).ok()?;
    (about.is_file() && about.len() <= MAX_BYTES).then(|| std::fs::read(file).ok()).flatten()
}

fn mark(cwd: &Path, files: &[Change]) -> String {
    let mut hash = Sha256::new();
    for f in files {
        hash.update(format!("{}\0{:?}\0", f.path, f.what));
        match content(cwd, &f.path) {
            Some(bytes) => hash.update(Sha256::digest(bytes)),
            // Too big to read: its size and time tell.
            None => hash.update(format!(
                "{:?}",
                std::fs::symlink_metadata(cwd.join(&f.path)).ok().map(|m| (m.len(), m.modified().ok()))
            )),
        }
    }
    hash.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// `@@ -1,2 +3,4 @@`: how many lines leave, where the new ones start and how many they are.
fn hunk(line: &str) -> Option<(u32, u32, u32)> {
    let mut parts = line.strip_prefix("@@ -")?.split(' ');
    let pair = |text: &str| {
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));
        Some((start.parse::<u32>().ok()?, count.parse::<u32>().ok()?))
    };
    let (_, old) = pair(parts.next()?)?;
    let (start, new) = pair(parts.next()?.strip_prefix('+')?)?;
    Some((old, start, new))
}

/// The path in `--- a/x` or `+++ b/x`; `None` for `/dev/null`.
fn named(rest: &str) -> Option<String> {
    let rest = rest.trim_end_matches(['\t', '\r']);
    let rest = rest.strip_prefix('"').and_then(|r| r.strip_suffix('"')).unwrap_or(rest);
    rest.strip_prefix("a/").or_else(|| rest.strip_prefix("b/")).map(String::from)
}

fn parse(diff: &str) -> Changes {
    let mut all = Changes::default();
    let mut lines = diff.split('\n').peekable();
    while let Some(line) = lines.next() {
        let Some(header) = line.strip_prefix("diff --git ") else { continue };
        let mut file = Change { path: String::new(), what: What::Changed, added: 0, removed: 0 };
        // A picture has no other line with its name.
        file.path = header.rsplit_once(" b/").map_or("", |(_, p)| p).trim_end_matches('"').into();
        let mut new_lines = BTreeMap::new();
        let mut only_mode = true;
        while let Some(line) = lines.next_if(|l| !l.starts_with("diff --git ")) {
            if let Some((mut old, mut at, mut new)) = hunk(line) {
                // Counted, because a line of the file may look like one of git.
                (file.removed, file.added) = (file.removed + old, file.added + new);
                while old + new > 0 {
                    match lines.next() {
                        Some(l) if l.starts_with('-') => old = old.saturating_sub(1),
                        Some(l) if l.starts_with('+') => {
                            new_lines.insert(at, l[1..].trim_end_matches('\r').into());
                            (at, new) = (at + 1, new.saturating_sub(1));
                        }
                        Some(_) => {} // "\ No newline at end of file"
                        None => break,
                    }
                }
            } else if line.starts_with("new file") {
                file.what = What::New;
            } else if line.starts_with("deleted file") {
                file.what = What::Deleted;
            } else if let Some(to) = line.strip_prefix("rename to ") {
                (file.what, file.path) = (What::Renamed, to.trim_matches('"').into());
            } else if let Some(path) = line.strip_prefix("--- ").or_else(|| line.strip_prefix("+++ ")).and_then(named) {
                file.path = path;
            } else if line.is_empty() || line.starts_with("old mode") || line.starts_with("new mode") {
                continue;
            }
            only_mode = false;
        }
        if !only_mode && !file.path.is_empty() {
            all.lines.insert(file.path.clone(), new_lines);
            all.files.push(file);
        }
    }
    all
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn run(dir: &Path, args: &[&str]) {
        let mut cmd = std::process::Command::new("git");
        cmd.args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir);
        assert!(cmd.output().unwrap().status.success(), "{args:?}");
    }

    pub fn write(dir: &Path, path: &str, text: &str) {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    pub fn commit(dir: &Path) {
        run(dir, &["init", "-q"]);
        run(dir, &["add", "-A"]);
        run(dir, &["commit", "-qm", "x", "--allow-empty"]);
    }

    #[tokio::test]
    async fn everything_since_the_last_commit_with_its_lines() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for (path, text) in
            [("a b.ts", "1\n2\n3\n"), ("gone.ts", "x\n"), ("old.ts", "same\nsame\nsame\n"), ("sub/c.ts", "c\n")]
        {
            write(d, path, text);
        }
        write(d, ".gitignore", "ignored\n");
        commit(d);
        write(d, "a b.ts", "1\n-- two\n3\n++ four\n");
        std::fs::remove_file(d.join("gone.ts")).unwrap();
        run(d, &["mv", "old.ts", "moved.ts"]);
        write(d, "sub/ç.ts", "new\n");
        write(d, "ignored", "x");
        let all = read(d).await.unwrap();
        let seen: Vec<_> = all.files.iter().map(|f| (f.path.as_str(), f.what, f.added, f.removed)).collect();
        assert_eq!(
            seen,
            [
                ("a b.ts", What::Changed, 2, 1),
                ("gone.ts", What::Deleted, 0, 1),
                ("moved.ts", What::Renamed, 0, 0),
                ("sub/ç.ts", What::New, 1, 0)
            ]
        );
        assert_eq!(all.lines["a b.ts"], BTreeMap::from([(2, "-- two".into()), (4, "++ four".into())]));
        // From a folder inside, only what is in it, by its path from there.
        let inner = read(&d.join("sub")).await.unwrap();
        assert_eq!(inner.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["ç.ts"]);
        write(d, "sub/ç.ts", "other\n");
        assert_ne!(read(d).await.unwrap().mark, all.mark, "another content is another mark");
    }

    #[tokio::test]
    async fn without_a_commit_all_is_new_and_without_git_it_says_so() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.ts", "1\n");
        assert!(read(dir.path()).await.unwrap_err().contains("not in a git repository"));
        run(dir.path(), &["init", "-q"]);
        run(dir.path(), &["add", "a.ts"]);
        assert_eq!(read(dir.path()).await.unwrap().files[0].what, What::New);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_is_not_followed() {
        let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write(out.path(), "key", "secret");
        commit(dir.path());
        std::os::unix::fs::symlink(out.path().join("key"), dir.path().join("link.ts")).unwrap();
        let all = read(dir.path()).await.unwrap();
        assert!(all.files.len() == 1 && all.lines["link.ts"].is_empty() && content(dir.path(), "link.ts").is_none());
    }
}
