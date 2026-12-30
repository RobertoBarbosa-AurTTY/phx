//! Child processes: always with a limit of time, and never left behind.
use crate::{env, paths, text};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

const KEPT: usize = 200_000;

pub struct Output {
    pub text: String,
    pub code: i32,
    /// phx ended it: it took too long, or it was told to stop.
    pub cut: bool,
}

/// Where programs are looked for. A window opened from the menu of the desktop does not get what the user's shell adds.
pub fn path() -> &'static OsStr {
    static PATH: LazyLock<OsString> = LazyLock::new(|| {
        let given = std::env::var_os("PATH").unwrap_or_default();
        let mut all: Vec<PathBuf> = std::env::split_paths(&given).collect();
        for folder in [".local/bin", ".bun/bin", ".cargo/bin", ".npm-global/bin"] {
            let folder = paths::home().join(folder);
            if folder.is_dir() && !all.contains(&folder) {
                all.push(folder);
            }
        }
        std::env::join_paths(all).unwrap_or(given)
    });
    &PATH
}

/// A command in its own process group, which dies with the handle.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(found(program.as_ref()));
    cmd.env("PATH", path()).kill_on_drop(true);
    alone(&mut cmd);
    cmd
}

/// Its own process group; on Windows, no console window of its own.
fn alone(cmd: &mut Command) {
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}

#[cfg(not(windows))]
fn found(program: &OsStr) -> &OsStr {
    program
}

/// `sh` is the one of Git for Windows, which is not in the PATH: only `git` is.
#[cfg(windows)]
fn found(program: &OsStr) -> &OsStr {
    static SH: LazyLock<OsString> = LazyLock::new(|| {
        let of_git = |dir: PathBuf| Some(dir.parent()?.join("bin/sh.exe")).filter(|sh| sh.is_file());
        let git = std::env::split_paths(path()).filter(|dir| dir.join("git.exe").is_file());
        git.filter_map(of_git).next().map_or_else(|| "sh".into(), PathBuf::into_os_string)
    });
    if program == "sh" { &SH } else { program }
}

/// Ends the whole group of a process started by [`command`]: a shell does not take its children along.
#[cfg(unix)]
pub async fn kill_group(pid: u32, signal: &str) {
    let _ = Command::new("kill").args([signal, "--", &format!("-{pid}")]).stderr(Stdio::null()).status().await;
}

/// Windows has no request to end that a program without a window hears: it is always made to.
#[cfg(windows)]
pub async fn kill_group(pid: u32, _signal: &str) {
    let mut cmd = Command::new("taskkill");
    cmd.args(["/T", "/F", "/PID", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null());
    alone(&mut cmd);
    let _ = cmd.status().await;
}

/// Runs a `!` line or a flow step with the user's shell; stdout and stderr together, the last 200,000 bytes.
pub async fn run(line: &str, cwd: &Path, limit: Duration) -> Output {
    // On Windows `SHELL` is a path only Git's own programs understand.
    let shell = env::var("SHELL").filter(|_| cfg!(unix)).unwrap_or_else(|| "sh".into());
    let mut cmd = command(shell);
    cmd.arg("-c").arg(line).current_dir(cwd).envs(env::secrets());
    finish(cmd, limit, std::future::pending()).await
}

/// The same for a command from [`command`], which also ends, with all it started, as soon as `stop` does.
pub async fn finish(mut cmd: Command, limit: Duration, stop: impl Future<Output = ()>) -> Output {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return Output { text: e.to_string(), code: 127, cut: false },
    };
    let pid = child.id();
    let (Some(mut out), Some(mut err)) = (child.stdout.take(), child.stderr.take()) else {
        return Output { text: "no output pipe".into(), code: 127, cut: false };
    };
    let mut kept: Vec<u8> = Vec::new();
    let reading = async {
        let (mut a, mut b) = ([0u8; 8192], [0u8; 8192]);
        let (mut out_open, mut err_open) = (true, true);
        while out_open || err_open {
            tokio::select! {
                n = out.read(&mut a), if out_open => match n { Ok(n) if n > 0 => kept.extend(&a[..n]), _ => out_open = false },
                n = err.read(&mut b), if err_open => match n { Ok(n) if n > 0 => kept.extend(&b[..n]), _ => err_open = false },
            }
            if kept.len() > 2 * KEPT {
                kept.drain(..kept.len() - KEPT);
            }
        }
        child.wait().await.ok().and_then(|s| s.code()).unwrap_or(1)
    };
    let done = tokio::select! {
        code = reading => Ok(code),
        () = tokio::time::sleep(limit) => Err(format!("timed out after {}s", limit.as_secs())),
        () = stop => Err("stopped".into()),
    };
    let start = kept.len().saturating_sub(KEPT);
    let mut text = String::from_utf8_lossy(&kept[start..]).into_owned();
    let cut = done.is_err();
    let code = match done {
        Ok(code) => code,
        Err(why) => {
            if let Some(pid) = pid {
                kill_group(pid, "-KILL").await;
            }
            text.push_str(&format!("\n[{why}]"));
            1
        }
    };
    if text.is_empty() {
        text = "(no output)".into();
    }
    Output { text, code, cut }
}

/// The stdout of a program that ended well within `limit`. Arguments go as they are: no shell reads them.
pub async fn output(program: &str, args: &[&str], cwd: Option<&Path>, limit: Duration) -> Option<String> {
    let mut cmd = command(program);
    cmd.args(args).stdin(Stdio::null());
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    let out = tokio::time::timeout(limit, cmd.output()).await.ok()?.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Starts a desktop helper (notification, viewer) and forgets it. False when it is not installed.
pub fn detach(program: &str, args: &[&str]) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    alone(&mut cmd);
    cmd.spawn().is_ok()
}

/// To the desktop's trash; false when it could not.
pub async fn trash(files: &[PathBuf]) -> bool {
    let mut cmd = command("gio");
    cmd.arg("trash").arg("--").args(files).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.status().await.is_ok_and(|s| s.success())
}

pub async fn git_branch(cwd: &Path) -> Option<String> {
    let out = output("git", &["rev-parse", "--abbrev-ref", "HEAD"], Some(cwd), Duration::from_secs(2)).await?;
    Some(out.trim().to_string()).filter(|b| !b.is_empty())
}

/// Files offered by `@`: what git tracks, or a shallow walk outside git.
pub async fn project_files(cwd: &Path) -> Vec<String> {
    let args = ["ls-files", "--cached", "--others", "--exclude-standard"];
    if let Some(out) = output("git", &args, Some(cwd), Duration::from_secs(3)).await {
        return out.lines().filter(|l| !l.is_empty()).take(20_000).map(String::from).collect();
    }
    let root = cwd.to_path_buf();
    tokio::task::spawn_blocking(move || walk(&root)).await.unwrap_or_default()
}

const SKIP: [&str; 8] = ["node_modules", ".git", "dist", "build", ".cache", "target", ".venv", "__pycache__"];

fn walk(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = folders.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let hidden = depth == 0 && name.starts_with('.') && name != ".claude";
            if hidden || SKIP.contains(&name.as_str()) || found.len() >= 5000 {
                continue;
            }
            match entry.file_type() {
                Ok(t) if t.is_dir() && depth < 4 => folders.push((entry.path(), depth + 1)),
                Ok(t) if !t.is_dir() => found.push(crate::paths::relative_to(root, &entry.path())),
                _ => {}
            }
        }
    }
    found.sort();
    found
}

/// Desktop notification, and the urgency hint of the terminal's window. Both are best effort.
pub fn notify(title: &str, body: &str, urgent: bool) {
    // Tests run without a desktop, and must not write on the user's.
    if env::var("PHX_NO_NOTIFY").is_some() {
        return;
    }
    let level = if urgent { "critical" } else { "normal" };
    detach("notify-send", &["-a", "phx", "-u", level, "-i", "dialog-information", "--", title, text::head(body, 300)]);
    if let Some(window) = env::var("WINDOWID").filter(|w| w.bytes().all(|b| b.is_ascii_digit())) {
        detach("xdotool", &["set_window", "--urgency", "1", &window]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn joins_output_and_gives_the_code() {
        let r = run("echo a; echo b >&2; exit 3", Path::new("/"), Duration::from_secs(5)).await;
        assert_eq!(r.code, 3);
        assert!(r.text.contains('a') && r.text.contains('b'));
    }

    #[tokio::test]
    async fn a_command_that_hangs_ends_with_its_children() {
        let started = std::time::Instant::now();
        let r = run("sleep 30 & sleep 30", Path::new("/"), Duration::from_millis(300)).await;
        assert_eq!(r.code, 1);
        assert!(r.text.contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn one_told_to_stop_ends_with_its_children() {
        let mut cmd = command("sh");
        cmd.args(["-c", "echo a; sleep 30 & sleep 30"]);
        let started = std::time::Instant::now();
        let r = finish(cmd, Duration::from_secs(20), tokio::time::sleep(Duration::from_millis(300))).await;
        assert!(r.cut && r.text.contains("[stopped]") && started.elapsed() < Duration::from_secs(5), "{}", r.text);
    }

    #[test]
    fn walks_without_heavy_folders() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["a.rs", "src/b.rs", "node_modules/c.js", ".hidden/d"] {
            let file = dir.path().join(f);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        assert_eq!(walk(dir.path()), ["a.rs", "src/b.rs"]);
    }
}
