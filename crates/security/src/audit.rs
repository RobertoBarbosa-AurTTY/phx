//! Layer 1 of the security audit: runs gitleaks, osv-scanner and semgrep on a folder and, for each finding, carries the
//! exact command that produced it (so you can run it yourself), where to look, and the tool's own words. It only reads the
//! folder; it runs no code of the target, calls no model, and sends nothing anywhere. "No findings" means these checks found
//! nothing, not that the system is safe. The report (see `report`) groups the findings and explains each subject.
use crate::report::{Report, build_report, is_secret};
use crate::scanners::{Finding, SCANNERS, Scanner, ScannerId, Severity, by_severity, dedupe, mask_secret};
use phx_base::shell;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

/// No single tool may wander forever: a scan of a huge tree stops here instead of running for an hour.
const PER_TOOL: Duration = Duration::from_secs(300);
const AROUND: u32 = 3;

/// What the audit reports as it runs, so a screen can show the work happening, not just the result.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Event {
    Start {
        scanner: ScannerId,
        label: String,
        finds: String,
        bin: String,
        version: String,
        command: String,
    },
    Finding {
        finding: Box<Finding>,
    },
    Tool {
        scanner: ScannerId,
        ms: u128,
        count: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    Missing {
        scanner: ScannerId,
        label: String,
        finds: String,
        install: String,
    },
    Report {
        report: Report,
    },
    Done {
        total: usize,
        high: usize,
        tools: usize,
    },
    /// The target was refused before any tool ran (see [`confine`]).
    Refused {
        reason: String,
    },
}

/// Why a target is not audited as given. The whole disk or a home folder would set gitleaks loose over everything
/// unrelated and never finish: the audit is for a project's own folder, or for one file of it.
pub fn confine(dir: &Path) -> Result<(), String> {
    if dir.is_file() {
        return Ok(());
    }
    if !dir.is_dir() {
        return Err(format!("Not a file or folder: {}", dir.display()));
    }
    let canonical = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    if canonical.parent().is_none() {
        return Err("Refusing to audit the whole filesystem: point it at a project's folder.".into());
    }
    // Both sides resolved: on Windows a canonical path starts with `\\?\`, and the plain home never matched it.
    let home = phx_base::paths::home();
    if canonical == home.canonicalize().unwrap_or(home) {
        return Err("Refusing to audit the entire home folder: point it at a project inside it.".into());
    }
    Ok(())
}

async fn run(bin: &str, args: &[String], cwd: &Path) -> (String, String, i32, u128) {
    let started = Instant::now();
    let mut cmd = shell::command(bin);
    cmd.args(args).current_dir(cwd).stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let Ok(mut child) = cmd.spawn() else { return (String::new(), format!("{bin}: could not start"), 127, 0) };
    let pid = child.id();
    let (Some(mut out), Some(mut err)) = (child.stdout.take(), child.stderr.take()) else {
        return (String::new(), "no output pipe".into(), 127, 0);
    };
    let collected = tokio::time::timeout(PER_TOOL, async {
        let (mut o, mut e) = (Vec::new(), Vec::new());
        let _ = tokio::join!(out.read_to_end(&mut o), err.read_to_end(&mut e));
        let code = child.wait().await.ok().and_then(|s| s.code()).unwrap_or(1);
        (o, e, code)
    })
    .await;
    let ms = started.elapsed().as_millis();
    match collected {
        Ok((o, e, code)) => {
            (String::from_utf8_lossy(&o).into_owned(), String::from_utf8_lossy(&e).into_owned(), code, ms)
        }
        Err(_) => {
            if let Some(pid) = pid {
                shell::kill_group(pid, "-KILL").await;
            }
            (String::new(), format!("timed out after {}s", PER_TOOL.as_secs()), 124, ms)
        }
    }
}

/// Shell-quotes an argument so the printed command can be pasted and run as it stands.
fn quote(s: &str) -> String {
    if s.chars().all(|c| c.is_ascii_alphanumeric() || "./:@=-_".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// Makes a finding's path relative to the folder, fills the code snippet from disk, and masks secrets.
fn localize(mut f: Finding, dir: &Path) -> Finding {
    if let Some(pkg) = f.pkg.as_mut()
        && let Some(manifest) = pkg.manifest.as_ref()
    {
        let rel = Path::new(manifest).strip_prefix(dir).ok().map(|p| p.display().to_string());
        pkg.manifest = Some(rel.filter(|r| !r.is_empty()).unwrap_or_else(|| manifest.clone()));
    }
    let Some(file) = f.file.clone() else {
        f.evidence = mask_secret(&f.evidence);
        return f;
    };
    let abs = if Path::new(&file).is_absolute() { PathBuf::from(&file) } else { dir.join(&file) };
    let rel = abs.strip_prefix(dir).ok().map(|p| p.display().to_string()).filter(|r| !r.is_empty()).unwrap_or(file);
    if let (Some(line), false) = (f.line, f.scanner == ScannerId::Secrets)
        && let Ok(text) = std::fs::read_to_string(&abs)
    {
        let lines: Vec<&str> = text.split('\n').collect();
        if f.evidence.is_empty() {
            f.evidence = lines.get(line as usize - 1).map(|l| l.trim().to_string()).unwrap_or_default();
        }
        // Never the code around a secret: the value may go on in the next lines.
        if !is_secret(&f) {
            let from = line.saturating_sub(AROUND).max(1);
            let slice: Vec<String> = lines[from as usize - 1..(line + AROUND).min(lines.len() as u32) as usize]
                .iter()
                .map(|l| l.chars().take(240).collect())
                .collect();
            f.context = Some(crate::scanners::Context {
                from,
                lines: mask_secret(&slice.join("\n")).split('\n').map(ToString::to_string).collect(),
            });
        }
    }
    // A key has any format: on its line, every quoted text is hidden.
    if is_secret(&f) {
        f.evidence = quoted_out(&f.evidence);
    }
    f.where_ = format!("{rel}:{}", f.line.map_or("?".into(), |l| l.to_string()));
    f.file = Some(rel);
    f.evidence = mask_secret(&f.evidence);
    f
}

/// On a secret's line, every quoted run of 4+ characters becomes `"…REDACTED"`: a key has any shape, so the
/// value is hidden whatever it looks like. (The `regex` crate has no back-references, so this scans by hand.)
fn quoted_out(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if matches!(c, '"' | '\'' | '`')
            && let Some(end) = (i + 1..chars.len()).find(|&j| chars[j] == c)
            && end - i >= 5
        {
            out.push(c);
            out.push_str("…REDACTED");
            out.push(c);
            i = end + 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Runs every tool in turn against `target` (a folder, or one file: an endpoint, a job, a script), reporting each step
/// through `emit` as it happens. The caller decides what to do with the stream: print it live, collect it, render a report.
pub async fn run_audit(target: &Path, mut emit: impl FnMut(Event)) {
    if let Err(reason) = confine(target) {
        emit(Event::Refused { reason });
        return;
    }
    let one_file = target.is_file();
    let dir = if one_file { target.parent().unwrap_or(target) } else { target };
    let (mut total, mut high, mut tools) = (0, 0, 0);
    let mut all: Vec<Finding> = vec![];
    for s in &SCANNERS {
        // One file has no dependencies of its own: they belong to the project.
        if one_file && s.id == ScannerId::Deps {
            continue;
        }
        let Some(bin) = which(s.bin) else {
            emit(Event::Missing {
                scanner: s.id,
                label: s.label.into(),
                finds: s.finds.into(),
                install: s.install.into(),
            });
            continue;
        };
        tools += 1;
        let mut args = (s.args)(&target.to_string_lossy());
        // gitleaks needs a git repo; on a plain folder or one file, scan what is there as it is.
        if s.id == ScannerId::Secrets && (one_file || !dir.join(".git").exists()) {
            args.push("--no-git".into());
        }
        // Some tools write their JSON to a file, not stdout: give them a temp path and read it back.
        let temp = s.report_to.map(|to| {
            let dir = std::env::temp_dir().join(format!("phx-audit-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join("report.json");
            args.extend((to)(&path.to_string_lossy()));
            path
        });
        let version = version_of(s, dir).await;
        let shown: Vec<String> = args
            .iter()
            .map(|a| {
                if temp.as_deref().map(|t| t.to_string_lossy()) == Some(a.clone().into()) {
                    "report.json".into()
                } else {
                    a.clone()
                }
            })
            .collect();
        let command = format!(
            "{} {}{}",
            quote(s.bin),
            shown.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" "),
            if temp.is_some() { "   # then: cat report.json" } else { "" }
        );
        emit(Event::Start {
            scanner: s.id,
            label: s.label.into(),
            finds: s.finds.into(),
            bin: s.bin.into(),
            version,
            command,
        });

        let (out, err, code, ms) = run(&bin.to_string_lossy(), &args, dir).await;
        let json = match &temp {
            Some(path) => {
                let text = std::fs::read_to_string(path).unwrap_or_default();
                let _ = std::fs::remove_dir_all(path.parent().unwrap_or(path));
                text
            }
            None => out,
        };
        let mut found = dedupe((s.parse)(&json).into_iter().map(|f| localize(f, dir)).collect());
        found.sort_by(by_severity);
        all.extend(found.iter().cloned());
        for finding in &found {
            emit(Event::Finding { finding: Box::new(finding.clone()) });
            total += 1;
            if matches!(finding.severity, Severity::Critical | Severity::High) {
                high += 1;
            }
        }
        // A tool that failed checked nothing: "0 findings" would read as clean.
        let note = (found.is_empty() && code != 0)
            .then(|| format!("exited {code}: {}", err.trim().lines().last().unwrap_or("")));
        if note.is_some() {
            tools -= 1;
        }
        emit(Event::Tool { scanner: s.id, ms, count: found.len(), note });
    }
    emit(Event::Report { report: build_report(&target.to_string_lossy(), all) });
    emit(Event::Done { total, high, tools });
}

async fn version_of(s: &Scanner, dir: &Path) -> String {
    let arg = if s.bin == "gitleaks" { "version" } else { "--version" };
    shell::output(s.bin, &[arg], Some(dir), Duration::from_secs(10))
        .await
        .unwrap_or_default()
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// The binary on PATH, or under ~/.local/bin where pipx and others put it (`shell::path` has both).
fn which(bin: &str) -> Option<PathBuf> {
    let file = format!("{bin}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(shell::path()).map(|d| d.join(&file)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_whole_disk_and_the_home_folder_are_refused() {
        assert!(confine(Path::new("/")).is_err());
        assert!(confine(&phx_base::paths::home()).is_err());
        let dir = tempfile::tempdir().unwrap();
        assert!(confine(dir.path()).is_ok());
    }

    #[tokio::test]
    async fn refuses_the_home_folder_through_the_stream() {
        let mut events = vec![];
        run_audit(&phx_base::paths::home(), |e| events.push(e)).await;
        assert!(matches!(events.as_slice(), [Event::Refused { .. }]));
    }

    #[test]
    fn one_file_is_accepted_and_a_missing_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let job = dir.path().join("job.py");
        std::fs::write(&job, "print(1)").unwrap();
        assert!(confine(&job).is_ok());
        assert!(confine(&dir.path().join("gone.py")).is_err());
    }

    #[test]
    fn a_program_of_the_path_is_found_on_every_system() {
        assert!(which("cargo").is_some());
        assert!(which("no-such-scanner").is_none());
    }

    #[test]
    fn a_finding_is_made_relative_and_its_snippet_filled_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("app.py"), "a\nb\nq = run(sql)\nc\nd").unwrap();
        let mut f = crate::scanners::Finding {
            scanner: ScannerId::Code,
            rule: "sqli".into(),
            severity: Severity::High,
            title: "t".into(),
            where_: String::new(),
            file: Some(dir.path().join("app.py").display().to_string()),
            line: Some(3),
            evidence: String::new(),
            refs: vec![],
            key: "k".into(),
            message: None,
            confidence: None,
            exploited: false,
            links: vec![],
            pkg: None,
            affected: None,
            context: None,
            commit: None,
        };
        f = localize(f, dir.path());
        assert_eq!(f.where_, "app.py:3");
        assert_eq!(f.evidence, "q = run(sql)");
        assert_eq!(f.context.unwrap().lines.len(), 5);
    }
}
