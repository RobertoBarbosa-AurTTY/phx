//! What is different from the last commit, as git tells it.
use phx_base::shell;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LIMIT: Duration = Duration::from_secs(60);
/// More than this is not one change: a folder that should be ignored, most of the time.
const MOST: usize = 2000;
/// Bigger than this it was not written by hand.
const MAX_BYTES: u64 = 1024 * 1024;
/// What git compares with when nothing was committed yet.
const NOTHING: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// Without git the folder is walked: past this many entries it is not one project.
const WALKED: usize = 50_000;
/// What tools write, not people.
const BUILT: [&str; 9] =
    ["node_modules", "target", "dist", "build", "out", "coverage", "vendor", "venv", "__pycache__"];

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
    /// The commit it is compared with; none without git.
    pub base: Option<String>,
}

/// A folder as it was when a piece of work began, to tell later what that work changed.
#[derive(Clone, Debug)]
pub struct Start {
    at: SystemTime,
    head: Option<String>,
    /// What was already different from the last commit, and its content: it is not of this work until it changes again.
    files: BTreeMap<String, String>,
}

async fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    // The settings of the repository may name programs to run: none of them is needed here.
    let all: Vec<&str> =
        ["-c", "core.fsmonitor=false", "-c", "core.quotepath=off"].iter().chain(args).copied().collect();
    shell::output("git", &all, Some(cwd), LIMIT).await
}

/// A file as it was at `base`, by its path from `cwd`.
pub async fn before(cwd: &Path, base: &str, path: &str) -> Option<String> {
    git(cwd, &["show", &format!("{base}:./{path}")]).await
}

async fn head(cwd: &Path) -> Option<String> {
    git(cwd, &["rev-parse", "--verify", "--quiet", "HEAD"]).await.map(|h| h.trim().to_string())
}

/// All that is not committed in `cwd`.
pub async fn read(cwd: &Path) -> Result<Changes, String> {
    against(cwd, head(cwd).await).await
}

/// All that is different from a commit; from nothing, when there is none.
async fn against(cwd: &Path, base: Option<String>) -> Result<Changes, String> {
    if git(cwd, &["rev-parse", "--show-prefix"]).await.is_none() {
        return Err(
            "CodeTrust compares with the last commit: this folder is not in a git repository, or git is not installed."
                .into(),
        );
    }
    let base = base.unwrap_or_else(|| NOTHING.into());
    let args = [
        "diff",
        &base,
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
            changes.add(&cwd, path, What::New);
        }
        changes.files.sort_by(|a, b| a.path.cmp(&b.path));
        changes.mark = mark(&cwd, &changes.files);
        changes.base = Some(base);
        Ok(changes)
    })
    .await
    .map_err(|e| format!("Could not read the changes: {e}"))?
}

impl Changes {
    /// A file of which only the content is known: all of it counts as new.
    fn add(&mut self, cwd: &Path, path: &str, what: What) {
        let lines: BTreeMap<u32, String> = content(cwd, path)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .map(|text| (1..).zip(text.lines().map(String::from)).collect())
            .unwrap_or_default();
        self.files.push(Change { path: path.into(), what, added: lines.len() as u32, removed: 0 });
        self.lines.insert(path.into(), lines);
    }
}

pub async fn start(cwd: &Path) -> Start {
    let at = SystemTime::now();
    Start { head: head(cwd).await, ..started(cwd, at).await }
}

/// The same for a folder that was only met after the work began, at `at`. No commit is told: one may already be of this work, so
/// their time tells.
pub async fn started(cwd: &Path, at: SystemTime) -> Start {
    // What cannot be told now is told by the time of the files.
    let dirty = read(cwd).await.map(|c| c.files).unwrap_or_default();
    let cwd = cwd.to_path_buf();
    let files = tokio::task::spawn_blocking(move || {
        let before = |path: &str| {
            let written = std::fs::symlink_metadata(cwd.join(path)).and_then(|m| m.modified());
            written.map_or(true, |m| m < at)
        };
        let old = dirty.into_iter().filter(|f| before(&f.path));
        old.map(|f| (digest(&cwd, &f.path), f.path)).map(|(d, path)| (path, d)).collect()
    });
    Start { at, head: None, files: files.await.unwrap_or_default() }
}

/// What changed in `cwd` since `start`, committed or not. What was already different then, and still is as it was, stays out.
pub async fn since(cwd: &Path, start: &Start) -> Result<Changes, String> {
    let now = head(cwd).await;
    let base = if now == start.head {
        now
    } else {
        // Commits were made, or others were pulled: the newest one that is older than the work.
        let seconds = start.at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let older = git(cwd, &["rev-list", "-1", &format!("--before={seconds}"), "HEAD"]).await;
        older.map(|c| c.trim().to_string()).filter(|c| !c.is_empty())
    };
    let (dir, start) = (cwd.to_path_buf(), start.clone());
    match against(cwd, base).await {
        Ok(mut changes) => tokio::task::spawn_blocking(move || {
            changes.files.retain(|f| start.files.get(&f.path).is_none_or(|was| *was != digest(&dir, &f.path)));
            changes.lines.retain(|path, _| changes.files.iter().any(|f| f.path == *path));
            changes.mark = mark(&dir, &changes.files);
            Ok(changes)
        }),
        Err(_) => tokio::task::spawn_blocking(move || touched(&dir, start.at)),
    }
    .await
    .map_err(|e| format!("Could not read the changes: {e}"))?
}

/// The files written since `at`, where git cannot tell. What was deleted is not seen.
fn touched(cwd: &Path, at: SystemTime) -> Result<Changes, String> {
    let mut changes = Changes::default();
    let mut folders = vec![cwd.to_path_buf()];
    let mut seen = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > WALKED {
                return Err(format!("More than {WALKED} files, and no git to tell which ones changed."));
            }
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().to_string());
            let Ok(about) = entry.metadata() else { continue };
            if about.is_dir() {
                if !name.starts_with('.') && !BUILT.contains(&name.as_str()) {
                    folders.push(path);
                }
            } else if about.is_file() && about.modified().is_ok_and(|m| m >= at) {
                let Ok(inside) = path.strip_prefix(cwd) else { continue };
                let what = if about.created().is_ok_and(|c| c >= at) { What::New } else { What::Changed };
                changes.add(cwd, &inside.to_string_lossy().replace('\\', "/"), what);
            }
        }
    }
    if changes.files.len() > MOST {
        return Err(format!("More than {MOST} files were written: this is not one piece of work."));
    }
    changes.files.sort_by(|a, b| a.path.cmp(&b.path));
    changes.mark = mark(cwd, &changes.files);
    Ok(changes)
}

/// The change as a text, and the commits it is in.
pub async fn shown(cwd: &Path, changes: &Changes) -> (String, String) {
    let Some(base) = &changes.base else { return Default::default() };
    let mut args =
        // `[id].tsx` is a name, not a pattern.
        vec!["--literal-pathspecs", "diff", base, "--relative", "--no-ext-diff", "--no-textconv", "--no-color", "-M", "--"];
    let tracked = changes.files.iter().map(|f| f.path.as_str()).take(300);
    args.extend(tracked);
    let diff = git(cwd, &args).await.unwrap_or_default();
    let commits = if base == NOTHING { "HEAD".into() } else { format!("{base}..HEAD") };
    (diff, git(cwd, &["log", "--oneline", "-20", &commits]).await.unwrap_or_default())
}

/// Never through a link, which may point outside the project.
pub fn content(cwd: &Path, path: &str) -> Option<Vec<u8>> {
    let file = cwd.join(path);
    let about = std::fs::symlink_metadata(&file).ok()?;
    (about.is_file() && about.len() <= MAX_BYTES).then(|| std::fs::read(file).ok()).flatten()
}

fn hex(hash: Sha256) -> String {
    hash.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn digest(cwd: &Path, path: &str) -> String {
    match content(cwd, path) {
        Some(bytes) => hex(Sha256::new_with_prefix(bytes)),
        // Too big to read: its size and time tell.
        None => {
            format!("{:?}", std::fs::symlink_metadata(cwd.join(path)).ok().map(|m| (m.len(), m.modified().ok())))
        }
    }
}

fn mark(cwd: &Path, files: &[Change]) -> String {
    let mut hash = Sha256::new();
    for f in files {
        hash.update(format!("{}\0{:?}\0{}", f.path, f.what, digest(cwd, &f.path)));
    }
    hex(hash)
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

    fn paths(changes: &Changes) -> Vec<&str> {
        changes.files.iter().map(|f| f.path.as_str()).collect()
    }

    #[tokio::test]
    async fn only_what_the_work_changed_committed_or_not() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        for name in ["a.ts", "b.ts", "c.ts"] {
            write(d, name, "1\n");
        }
        commit(d);
        // Of somebody else, before the work: one stays as it is, the other is changed again.
        write(d, "b.ts", "theirs\n");
        write(d, "c.ts", "theirs\n");
        let began = start(d).await;
        assert!(since(d, &began).await.unwrap().files.is_empty());
        write(d, "a.ts", "mine\n");
        write(d, "c.ts", "mine\n");
        write(d, "new.ts", "mine\n");
        assert_eq!(paths(&since(d, &began).await.unwrap()), ["a.ts", "c.ts", "new.ts"]);
        // The clock of git counts seconds.
        tokio::time::sleep(Duration::from_millis(1100)).await;
        run(d, &["add", "a.ts", "new.ts"]);
        run(d, &["commit", "-qm", "the work"]);
        let after = since(d, &began).await.unwrap();
        assert_eq!(paths(&after), ["a.ts", "c.ts", "new.ts"], "a commit hides nothing");
        let (diff, commits) = shown(d, &after).await;
        assert!(diff.contains("+mine") && !diff.contains("b.ts") && commits.contains("the work"));
        assert_eq!(before(d, after.base.as_deref().unwrap(), "a.ts").await.as_deref(), Some("1\n"));
    }

    #[tokio::test]
    async fn what_was_pulled_is_not_of_the_work() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "a.ts", "1\n");
        commit(d);
        let began = start(d).await;
        write(d, "pulled.ts", "x\n");
        run(d, &["add", "."]);
        let mut old = std::process::Command::new("git");
        old.args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "theirs",
        ])
        .env("GIT_COMMITTER_DATE", "2020-01-01T00:00:00Z")
        .current_dir(d);
        assert!(old.output().unwrap().status.success());
        write(d, "a.ts", "2\n");
        assert_eq!(paths(&since(d, &began).await.unwrap()), ["a.ts"]);
    }

    #[tokio::test]
    async fn without_git_the_time_of_the_files_tells() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "old.ts", "1\n");
        tokio::time::sleep(Duration::from_millis(50)).await;
        let began = start(d).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        write(d, "src/new.ts", "1\n2\n");
        write(d, "node_modules/x/i.js", "1\n");
        write(d, ".cache/x", "1\n");
        let all = since(d, &began).await.unwrap();
        assert_eq!((paths(&all), all.files[0].added, all.base.is_none()), (vec!["src/new.ts"], 2, true));
        // A repository that the work itself began.
        run(d, &["init", "-q"]);
        assert!(paths(&since(d, &began).await.unwrap()).contains(&"src/new.ts"));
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
