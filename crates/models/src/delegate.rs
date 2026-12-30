//! Code handed to DeepSeek. The executor (Claude Code on DeepSeek) works on a copy of the repository, a git worktree of the
//! folder as it is now. phx runs the test there itself and keeps the result as a patch: the user's folder changes only when
//! the orchestrator, having read the diff, applies it.
use crate::deepseek;
use crate::helper::{Used, usage_file, usage_warning};
use crate::keys::Key;
use crate::mask::mask;
use crate::proxy;
use anyhow::{Context, bail, ensure};
use chrono::{DateTime, Utc};
use phx_base::{env, files, format, jsonl, paths, shell, text};
use phx_domain::session::ModelTokens;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Flash,
    Pro,
}

impl Level {
    pub fn name(self) -> &'static str {
        if self == Self::Flash { "flash" } else { "pro" }
    }

    fn model(self) -> &'static str {
        if self == Self::Flash { deepseek::FLASH } else { deepseek::PRO }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// A patch came back.
    #[default]
    Created,
    /// Nothing changed.
    Empty,
    /// It did not finish.
    Failed,
    Applied,
    Discarded,
}

/// A step in the life of a delegation, a line of the log.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Event {
    pub at: String,
    pub id: String,
    pub event: What,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The exit code of the test phx ran; none when none was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turns: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<usize>,
}

pub fn events_file() -> PathBuf {
    paths::deepseek().join("delegations.jsonl")
}

fn log(event: Event) {
    let _ = jsonl::append(&events_file(), &Event { at: Utc::now().to_rfc3339(), ..event });
}

#[derive(Debug, Deserialize)]
pub struct Order {
    pub task: String,
    pub directory: PathBuf,
    pub test: Option<String>,
    /// Gathered first with the free helper, so that the paid run is short.
    pub context: String,
    #[serde(default)]
    pub level: Level,
}

const EXECUTOR: &str = "You are an EXECUTOR called by the orchestrator (another agent), which already agreed on this task with the user. Apply the requested change directly, without asking for confirmation: no human is reading this session. Work only inside the current directory. Touch only what the task asks, run the given test or check and finish with: files changed, test result and any doubt or risk. If the task requires an architecture decision or business rule that is not described, do NOT make it up: stop and explain what is missing. Do not commit or push.";
/// It edits and runs tests.
const ALLOWED: &[&str] = &[
    "Read",
    "Edit",
    "Write",
    "Glob",
    "Grep",
    "Bash(deno test:*)",
    "Bash(deno check:*)",
    "Bash(deno lint:*)",
    "Bash(deno fmt:*)",
    "Bash(bun test:*)",
    "Bash(bunx tsc:*)",
    "Bash(npx tsc:*)",
    "Bash(npm test:*)",
    "Bash(npm run test:*)",
    "Bash(pytest:*)",
    "Bash(python3 -m pytest:*)",
    "Bash(cargo test:*)",
    "Bash(cargo check:*)",
    "Bash(git diff:*)",
    "Bash(git status:*)",
    "Bash(ls:*)",
];
const DENIED: &[&str] = &[
    "Read(./.env)",
    "Read(./.env.*)",
    "Read(**/.env)",
    "Read(**/.env.*)",
    "Bash(git commit:*)",
    "Bash(git push:*)",
    "Bash(git reset:*)",
    "Bash(git checkout:*)",
    "Bash(rm:*)",
    "Agent",
    "Task",
    "WebFetch",
    "WebSearch",
];
/// Installed and not in git: in the copy they are links, so that the test can run.
const DEPENDENCIES: [&str; 4] = ["node_modules", ".venv", "venv", "vendor"];
const DIFF_SHOWN: usize = 30_000;

/// Flash runs that failed in this project in the last two hours. Pro is dearer: it is accepted after two.
fn flash_failures(events: &[Event], project: &str, now: DateTime<Utc>) -> usize {
    let recent =
        |e: &&Event| DateTime::parse_from_rfc3339(&e.at).is_ok_and(|at| now - at.to_utc() < chrono::Duration::hours(2));
    let failed = |e: &&Event| match e.event {
        What::Failed | What::Empty => true,
        What::Created => e.test.is_some_and(|code| code != 0),
        _ => false,
    };
    let mine = events.iter().filter(|e| e.level == Some(Level::Flash) && e.project.as_deref() == Some(project));
    mine.filter(recent).filter(failed).count()
}

struct Finished {
    code: i32,
    stdout: String,
    stderr: String,
}

/// One killed for its time never looks like a success.
async fn run(mut command: tokio::process::Command, limit: Duration) -> anyhow::Result<Finished> {
    let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let pid = child.id();
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
    match tokio::time::timeout(limit, child.wait_with_output()).await {
        Ok(out) => {
            let out = out?;
            Ok(Finished { code: out.status.code().unwrap_or(137), stdout: text(out.stdout), stderr: text(out.stderr) })
        }
        Err(_) => {
            if let Some(pid) = pid {
                shell::kill_group(pid, "-KILL").await;
            }
            Ok(Finished { code: 124, stdout: String::new(), stderr: format!("stopped after {} s", limit.as_secs()) })
        }
    }
}

#[cfg(unix)]
fn link(from: &Path, to: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(from, to)
}

/// Not on Windows: deleting the copy could follow the link and delete the dependencies of the project.
#[cfg(not(unix))]
fn link(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

async fn git_raw(cwd: &Path, args: &[&str]) -> anyhow::Result<String> {
    let mut command = shell::command("git");
    command.args(args).current_dir(cwd);
    let r = run(command, Duration::from_secs(120)).await.context("could not run git")?;
    ensure!(r.code == 0, "git {}: {}", args.first().unwrap_or(&""), text::head(r.stderr.trim(), 1200));
    Ok(r.stdout)
}

async fn git(cwd: &Path, args: &[&str]) -> anyhow::Result<String> {
    git_raw(cwd, args).await.map(|out| out.trim().to_string())
}

/// The worktree, the commit its diff starts from and the dependencies linked into it.
struct Copy {
    root: PathBuf,
    path: PathBuf,
    base: String,
    linked: Vec<&'static str>,
}

impl Copy {
    /// The folder as it is now, with changes not committed and new files.
    async fn make(root: &Path, path: PathBuf) -> anyhow::Result<Self> {
        let head = git(root, &["rev-parse", "HEAD"]).await.context("the repository needs at least one commit")?;
        // Keeps the changes in a commit without touching the folder nor the list of stashes.
        let stash = git(root, &["stash", "create"]).await?;
        let base = if stash.is_empty() { head } else { stash };
        std::fs::create_dir_all(path.parent().unwrap_or(root))?;
        git(root, &["worktree", "add", "--detach", &path.to_string_lossy(), &base]).await?;
        let mut copy = Self { root: root.into(), path, base, linked: vec![] };
        if let Err(e) = copy.fill().await {
            copy.remove().await;
            return Err(e);
        }
        Ok(copy)
    }

    async fn fill(&mut self) -> anyhow::Result<()> {
        let new = git_raw(&self.root, &["ls-files", "--others", "--exclude-standard", "-z"]).await?;
        let new: Vec<&str> = new.split('\0').filter(|f| !f.is_empty()).collect();
        for file in &new {
            let (from, to) = (self.root.join(file), self.path.join(file));
            // Links could point out of the project: only files go.
            if from.symlink_metadata().is_ok_and(|m| m.is_file()) {
                std::fs::create_dir_all(to.parent().unwrap_or(&self.path))?;
                std::fs::copy(from, to)?;
            }
        }
        if !new.is_empty() {
            git(&self.path, &["add", "-A"]).await?;
            let commit = [
                "-c",
                "user.name=phx",
                "-c",
                "user.email=phx@localhost",
                "commit",
                "-q",
                "--no-verify",
                "--allow-empty",
                "-m",
                "base",
            ];
            git(&self.path, &commit).await?;
            self.base = git(&self.path, &["rev-parse", "HEAD"]).await?;
        }
        for name in DEPENDENCIES {
            let from = self.root.join(name);
            if from.is_dir() && link(&from, &self.path.join(name)).is_ok() {
                self.linked.push(name);
            }
        }
        Ok(())
    }

    /// The patch and its summary, without the links to the dependencies.
    async fn diff(&self) -> anyhow::Result<(String, String)> {
        git(&self.path, &["add", "-A"]).await?;
        let out: Vec<String> = self.linked.iter().map(|l| format!(":(exclude){l}")).collect();
        let of = |form| {
            let args = ["diff", "--cached", form, &self.base, "--", "."];
            args.into_iter().chain(out.iter().map(String::as_str)).collect::<Vec<_>>()
        };
        Ok((git_raw(&self.path, &of("--binary")).await?, git(&self.path, &of("--stat")).await?))
    }

    async fn remove(&self) {
        let _ = git(&self.root, &["worktree", "remove", "--force", &self.path.to_string_lossy()]).await;
        // Only the copy itself, never what its links point to.
        let _ = std::fs::remove_dir_all(&self.path);
        let _ = git(&self.root, &["worktree", "prune"]).await;
    }
}

fn patches() -> PathBuf {
    paths::deepseek().join("patches")
}

pub async fn delegate(order: &Order) -> anyhow::Result<String> {
    ensure!(
        order.context.trim().chars().count() >= 40,
        "context is required: gather it first with extract, which is free"
    );
    ensure!(
        !phx_domain::work::is_work(&order.directory),
        "this is a work project (/work): its code does not leave the computer"
    );
    ensure!(Key::Deepseek.read().is_some(), "there is no DeepSeek key: use /deepseek in phx");
    let root = git(&order.directory, &["rev-parse", "--show-toplevel"]).await;
    let root = PathBuf::from(
        root.with_context(|| format!("{} is not a git repository; do the task yourself", order.directory.display()))?,
    );
    ensure!(!phx_domain::work::is_work(&root), "this is a work project (/work): its code does not leave the computer");
    let project = paths::base_name(&root);
    if order.level == Level::Pro && env::var("DEEPSEEK_MCP_PRO_FREE").as_deref() != Some("1") {
        let failures = flash_failures(&jsonl::read(&events_file()), &project, Utc::now());
        ensure!(
            failures >= 2,
            "the pro level only kicks in after 2 flash failures in this project in the last 2 h (there were {failures}). Delegate with level \"flash\" and, if it fails, resend with the error"
        );
    }
    let id = format!("{}-{}", format::day(&Utc::now()), &uuid::Uuid::new_v4().to_string()[..8]);
    let copy = Copy::make(&root, paths::deepseek().join("work").join(&id)).await?;
    let done = execute(order, &id, &project, &copy).await;
    copy.remove().await;
    done
}

async fn execute(order: &Order, id: &str, project: &str, copy: &Copy) -> anyhow::Result<String> {
    let level = order.level;
    let base = Event { id: id.into(), level: Some(level), project: Some(project.into()), ..Event::default() };
    let folder = std::fs::canonicalize(&order.directory)?;
    let inside = folder.strip_prefix(std::fs::canonicalize(&copy.root)?).unwrap_or(Path::new(""));
    let folder = copy.path.join(inside);
    // The task names the real folder: in the copy the paths point to the copy.
    let here = |t: &str| t.replace(&*copy.root.to_string_lossy(), &copy.path.to_string_lossy());
    let test = order.test.as_deref().filter(|t| !t.trim().is_empty()).map(here);
    let mut request =
        format!("{}\n\nCONTEXT (gathered by the orchestrator):\n{}", here(&order.task), here(&order.context));
    if let Some(test) = &test {
        request += &format!("\n\nTest command: {test}");
    }
    let mut command = shell::command("claude");
    command.current_dir(&folder).envs(proxy::delegation_env(level.model()).await?);
    command.args([
        "-p",
        &request,
        "--model",
        level.model(),
        "--output-format",
        "json",
        "--permission-mode",
        "acceptEdits",
    ]);
    // No MCP server (this one would call itself) and no hooks.
    command.args([
        "--strict-mcp-config",
        "--settings",
        "{\"disableAllHooks\":true}",
        "--append-system-prompt",
        EXECUTOR,
    ]);
    command.arg("--allowedTools").args(ALLOWED).arg("--disallowedTools").args(DENIED);
    let started = Instant::now();
    let out = run(command, Duration::from_secs(20 * 60)).await.context("could not start claude")?;
    let Ok(said) = serde_json::from_str::<Value>(&out.stdout) else {
        log(Event { event: What::Failed, ..base });
        let error = if out.stderr.trim().is_empty() { &out.stdout } else { &out.stderr };
        bail!(
            "DeepClaude did not finish (code {}).\n{}\nNothing changed in the user's folder",
            out.code,
            text::tail(error, 800)
        );
    };
    let n = |k: &str| said["usage"][k].as_u64().unwrap_or(0);
    let tokens = ModelTokens {
        input_tokens: n("input_tokens"),
        output_tokens: n("output_tokens"),
        cache_read_input_tokens: n("cache_read_input_tokens"),
        cache_creation_input_tokens: n("cache_creation_input_tokens"),
    };
    let cost = deepseek::peak_price(level.model()).cost(&tokens);
    let status = if out.code == 0 { 200 } else { out.code };
    let used = Used::new("paid", status, &said["usage"], &mask(&order.task, &copy.root), started);
    Used { model: Some(level.model().into()), cost: Some(cost), id: Some(id.into()), ..used }.save();

    // The proof: run here, not by the executor, and its exit code is what counts.
    let (code, proof) = match &test {
        None => (None, "No proof: no test command was given. Run a test before applying.".to_string()),
        Some(line) => {
            let mut command = shell::command("sh");
            command.args(["-c", line]).current_dir(&folder);
            let t = run(command, Duration::from_secs(10 * 60)).await?;
            let all = format!("{}{}", t.stdout, t.stderr);
            let lines: Vec<&str> = all.trim().lines().collect();
            let end = |n: usize| lines[lines.len().saturating_sub(n)..].join("\n");
            let (mark, end) = if t.code == 0 { ("✓", end(5)) } else { ("✗ FAILED", end(40)) };
            let given = order.test.as_deref().unwrap_or_default();
            (Some(t.code), format!("Test run by phx: `{given}` → code {} {mark}\n{end}", t.code))
        }
    };
    let (patch, stat) = copy.diff().await?;
    let turns = said["num_turns"].as_u64();
    let mut answer = format!(
        "{}\n\n— DeepClaude {} · {} turns · ~US$ {cost:.4} (peak price)\n\n{proof}",
        said["result"].as_str().unwrap_or("(no text)"),
        level.name(),
        turns.unwrap_or(0)
    );
    if let Some(warning) = usage_warning(&jsonl::read(&usage_file())) {
        answer += &format!("\n\n{warning}");
    }
    let base = Event { test: code, turns, cost: Some(cost), ..base };
    if patch.trim().is_empty() {
        log(Event { event: What::Empty, ..base });
        return Ok(format!("{answer}\n\nThe executor did not change any file. Nothing to apply."));
    }
    // The last line is the total.
    log(Event { event: What::Created, files: Some(stat.lines().count().saturating_sub(1)), ..base });
    let file = patches().join(format!("{id}.patch"));
    files::write_private(&file, &patch)?;
    files::write_private(
        &file.with_extension("json"),
        json!({"root": copy.root, "created": Utc::now().to_rfc3339()}).to_string(),
    )?;
    let diff = if patch.len() <= DIFF_SHOWN {
        format!("```diff\n{patch}\n```")
    } else {
        format!("Large diff ({} characters): read it at {}", patch.len(), file.display())
    };
    Ok(format!(
        "{answer}\n\nPatch {id} (the user's folder has NOT changed yet):\n{stat}\n\n{diff}\n\nReview the diff. If it is right and the proof passed, call apply_delegation with id \"{id}\"; otherwise discard_delegation (and, if it makes sense, delegate again with the error, or with level \"pro\")."
    ))
}

/// The patch of an id. An id is a plain name, never a path.
fn patch_file(folder: &Path, id: &str) -> anyhow::Result<PathBuf> {
    let plain = matches!(Path::new(id).components().collect::<Vec<_>>()[..], [Component::Normal(_)]);
    ensure!(plain && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "that is not the id of a patch");
    let file = folder.join(format!("{id}.patch"));
    ensure!(file.exists(), "patch {id} does not exist (already applied or discarded?)");
    Ok(file)
}

fn forget(file: &Path) -> std::io::Result<()> {
    std::fs::remove_file(file)?;
    std::fs::remove_file(file.with_extension("json"))
}

pub async fn apply(id: &str) -> anyhow::Result<String> {
    let file = patch_file(&patches(), id)?;
    let root = files::read_json(&file.with_extension("json")).and_then(|m| m["root"].as_str().map(PathBuf::from));
    let root = root.context("phx does not know which folder this patch is of")?;
    let applied = git(&root, &["apply", "--whitespace=nowarn", &file.to_string_lossy()]).await;
    applied.with_context(|| {
        format!("the patch does not apply cleanly (did the folder change since?). It is still at {}", file.display())
    })?;
    forget(&file)?;
    log(Event { id: id.into(), event: What::Applied, ..Event::default() });
    let stat = git(&root, &["diff", "--stat"]).await?;
    Ok(format!(
        "Patch {id} applied to {}:\n{stat}\nTo undo, the user can use git diff/git restore on those files.",
        root.display()
    ))
}

pub fn discard(id: &str) -> anyhow::Result<String> {
    forget(&patch_file(&patches(), id)?)?;
    log(Event { id: id.into(), event: What::Discarded, ..Event::default() });
    Ok(format!("Patch {id} discarded."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pro_needs_recent_failures_of_flash_here() {
        let now = Utc::now();
        let ago = |hours| (now - chrono::Duration::hours(hours)).to_rfc3339();
        let e = |event, test, project: &str, level, at: String| Event {
            at,
            event,
            test,
            level: Some(level),
            project: Some(project.into()),
            ..Event::default()
        };
        let events = [
            e(What::Failed, None, "p", Level::Flash, ago(0)),
            e(What::Empty, None, "p", Level::Flash, ago(1)),
            e(What::Created, Some(1), "p", Level::Flash, ago(1)),
            e(What::Created, Some(0), "p", Level::Flash, ago(1)),
            e(What::Created, None, "p", Level::Flash, ago(1)),
            e(What::Failed, None, "other", Level::Flash, ago(1)),
            e(What::Failed, None, "p", Level::Pro, ago(1)),
            e(What::Failed, None, "p", Level::Flash, ago(3)),
        ];
        assert_eq!(flash_failures(&events, "p", now), 3);
    }

    #[tokio::test]
    async fn one_killed_for_its_time_is_no_success() {
        let sh = |line: &str| {
            let mut c = shell::command("sh");
            c.args(["-c", line]);
            c
        };
        assert_eq!(run(sh("exit 3"), Duration::from_secs(5)).await.unwrap().code, 3);
        assert_eq!(run(sh("sleep 30"), Duration::from_millis(100)).await.unwrap().code, 124);
        assert_eq!(run(sh("kill -9 $$"), Duration::from_secs(5)).await.unwrap().code, 137);
    }

    #[test]
    fn an_id_is_never_a_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a-1.patch"), "").unwrap();
        assert!(patch_file(dir.path(), "a-1").is_ok());
        for bad in ["../a-1", "", "a/b", "a.b", "gone"] {
            assert!(patch_file(dir.path(), bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn the_copy_has_the_folder_as_it_is_and_the_folder_stays() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(root.join("node_modules/x")).unwrap();
        let write = |f: &str, t: &str| std::fs::write(root.join(f), t).unwrap();
        for (file, text) in [("a", "old\n"), (".gitignore", "node_modules\n.env\n"), (".env", "SECRET=1\n")] {
            write(file, text);
        }
        git(&root, &["init", "-q"]).await.unwrap();
        git(&root, &["add", "-A"]).await.unwrap();
        git(&root, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]).await.unwrap();
        write("a", "changed\n");
        write("new", "n\n");
        let copy = Copy::make(&root, dir.path().join("work/1")).await.unwrap();
        let read = |f: &str| std::fs::read_to_string(copy.path.join(f)).ok();
        assert_eq!(
            (read("a").as_deref(), read("new").as_deref(), read(".env")),
            (Some("changed\n"), Some("n\n"), None)
        );
        assert!(copy.diff().await.unwrap().0.is_empty(), "nothing done yet");
        std::fs::write(copy.path.join("a"), "done\n").unwrap();
        let (patch, stat) = copy.diff().await.unwrap();
        assert!(
            patch.contains("-changed\n+done") && !patch.contains("node_modules") && stat.contains("1 file changed")
        );
        copy.remove().await;
        assert!(!copy.path.exists() && root.join("node_modules/x").exists());
        assert_eq!(std::fs::read_to_string(root.join("a")).unwrap(), "changed\n");
        let file = dir.path().join("p.patch");
        std::fs::write(&file, patch).unwrap();
        git(&root, &["apply", &file.to_string_lossy()]).await.unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a")).unwrap(), "done\n");
    }
}
