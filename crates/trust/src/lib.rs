//! CodeTrust: whether what changed since the last commit was verified, by what was seen when the project's own tools ran, and
//! never by what the agent that wrote it says. What did not run is "not verified", and never counts as passed.
mod changes;
mod commands;
mod security;

pub use changes::{Change, What};
pub use commands::{Plan, Planned};
pub use phx_security::Severity;

use changes::Changes;
use phx_base::{format, jsonl, paths, text};
use phx_domain::{redact::redact, test_runner};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tokio::sync::watch;

const TYPES_LIMIT: Duration = Duration::from_secs(5 * 60);
const TESTS_LIMIT: Duration = Duration::from_secs(10 * 60);
/// The most errors of types that are told one by one.
const TOLD: usize = 20;
/// The most past checks that are shown.
const SHOWN: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StageId {
    Changes,
    Types,
    Tests,
    Security,
}

/// From the best to the worst.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    NotApplicable,
    Verified,
    Warnings,
    NotVerified,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    pub id: StageId,
    pub state: State,
    /// What was seen, or why nothing was.
    pub seen: String,
    /// The commands and tools that saw it.
    pub how: String,
    pub ms: u64,
}

impl Stage {
    fn new(id: StageId) -> Self {
        Self { id, state: State::NotVerified, seen: String::new(), how: String::new(), ms: 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Certainty {
    /// A tool or a test showed it.
    Confirmed,
    /// A pattern that is often a flaw.
    Possible,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub stage: StageId,
    pub severity: Severity,
    pub certainty: Certainty,
    pub blocks: bool,
    pub title: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub evidence: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Approved,
    ApprovedWithWarnings,
    NeedsReview,
    Incomplete,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    You,
    Agent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub id: String,
    pub at: i64,
    pub ms: u64,
    pub cwd: PathBuf,
    pub by: By,
    /// What was asked for in the conversation, and what its last answer claims. Shown beside the facts, and never weighed.
    pub request: String,
    pub said: String,
    pub files: Vec<Change>,
    pub stages: Vec<Stage>,
    pub findings: Vec<Finding>,
    pub verdict: Verdict,
    pub reasons: Vec<String>,
    /// Of the files as they were checked.
    pub mark: String,
}

pub struct Asked {
    pub by: By,
    pub request: String,
    pub said: String,
}

/// What a check would do now, before anything runs.
#[derive(Debug, Serialize)]
pub struct Now {
    pub files: Vec<Change>,
    pub plan: Plan,
    pub mark: String,
}

/// Whether there is a repository to compare with.
pub fn applies(cwd: &Path) -> bool {
    cwd != paths::home() && cwd.ancestors().any(|d| d.join(".git").exists())
}

pub async fn now(cwd: &Path) -> Result<Now, String> {
    phx_security::audit::confine(cwd)?;
    let changes = changes::read(cwd).await?;
    let plan = planned(cwd, &changes).await?;
    Ok(Now { plan, files: changes.files, mark: changes.mark })
}

async fn planned(cwd: &Path, changes: &Changes) -> Result<Plan, String> {
    let (cwd, changes) = (cwd.to_path_buf(), changes.clone());
    tokio::task::spawn_blocking(move || commands::plan(&cwd, &changes)).await.map_err(|e| e.to_string())
}

/// Until it is told to stop. One that nobody can tell anymore goes on.
async fn told(mut stop: watch::Receiver<bool>) {
    if stop.wait_for(|s| *s).await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Checks what changed in `cwd`, telling each stage as it ends, and keeps the result.
pub async fn check(
    cwd: &Path,
    asked: Asked,
    stop: watch::Receiver<bool>,
    tell: impl FnMut(&Stage),
) -> Result<Check, String> {
    let check = check_only(cwd, asked, stop, tell).await?;
    jsonl::append(&file(), &check).map_err(|e| format!("Could not keep the check: {e}"))?;
    Ok(check)
}

async fn check_only(
    cwd: &Path,
    asked: Asked,
    stop: watch::Receiver<bool>,
    mut tell: impl FnMut(&Stage),
) -> Result<Check, String> {
    phx_security::audit::confine(cwd)?;
    let (at, started) = (format::now_ms(), Instant::now());
    let changes = changes::read(cwd).await?;
    if changes.files.is_empty() {
        return Err("Nothing changed since the last commit: there is nothing to check.".into());
    }
    let plan = planned(cwd, &changes).await?;
    let mut stages = vec![];
    let mut findings = vec![];
    let mut keep = |(stage, found): (Stage, Vec<Finding>)| {
        tell(&stage);
        stages.push(stage);
        findings.extend(found);
    };
    keep(look(cwd, &changes, started).await);
    keep(run(cwd, &plan, StageId::Types, &stop).await);
    keep(run(cwd, &plan, StageId::Tests, &stop).await);
    if !*stop.borrow() {
        tokio::select! {
            done = security::check(cwd, &changes) => keep(done),
            () = told(stop.clone()) => {}
        }
    }
    if *stop.borrow() {
        return Err("Stopped. Nothing was kept.".into());
    }
    let (mut verdict, mut reasons) = judge(&stages, &findings);
    if changes::read(cwd).await.is_ok_and(|c| c.mark != changes.mark) {
        verdict = Verdict::Incomplete;
        reasons.insert(0, "The files changed while they were checked: check again when nobody is editing them.".into());
    }
    let clean = |text: &str, most: usize| redact(text::head(&text::sanitize(text), most), cwd, true).text;
    for f in &mut findings {
        (f.title, f.evidence) = (clean(&f.title, 300), clean(&f.evidence, 6000));
    }
    for s in &mut stages {
        s.seen = clean(&s.seen, 2000);
    }
    Ok(Check {
        id: uuid::Uuid::new_v4().to_string(),
        at,
        ms: started.elapsed().as_millis() as u64,
        cwd: cwd.into(),
        by: asked.by,
        request: clean(&asked.request, 300),
        said: clean(&asked.said, 1000),
        files: changes.files,
        stages,
        findings,
        verdict,
        reasons: reasons.iter().map(|r| clean(r, 600)).collect(),
        mark: changes.mark,
    })
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// What changed, and whether the change makes itself easier to approve.
async fn look(cwd: &Path, changes: &Changes, started: Instant) -> (Stage, Vec<Finding>) {
    static TEST: LazyLock<Regex> = LazyLock::new(|| re(r"(^|/)(tests?|__tests__|specs?)/|[._-](test|spec)\.\w+$"));
    static OFF: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r"\b(?:it|test|describe)\.(?:skip|only|todo)\b|\bx(?:it|describe)\(|\bDeno\.test\.(?:ignore|only)\b|\bignore:\s*true|#\[ignore",
        )
    });
    static SILENT: LazyLock<Regex> = LazyLock::new(|| re(r"@ts-(?:ignore|nocheck|expect-error)\b|\bas any\b"));
    let mut found = vec![];
    let mut add = |severity, title: &str, file: &str, line: Option<u32>, evidence: String| {
        let (stage, certainty) = (StageId::Changes, Certainty::Confirmed);
        found.push(Finding {
            stage,
            severity,
            certainty,
            blocks: false,
            title: title.into(),
            file: Some(file.into()),
            line,
            evidence,
        });
    };
    for f in &changes.files {
        let is_test = TEST.is_match(&f.path);
        if f.what == What::Deleted && is_test && commands::is_code(&f.path) {
            add(Severity::Medium, "A test was deleted", &f.path, None, String::new());
        }
        let first = |re: &Regex| {
            changes
                .lines
                .get(&f.path)?
                .iter()
                .find(|(_, text)| re.is_match(text))
                .map(|(n, text)| (*n, text.trim().to_string()))
        };
        if commands::is_code(&f.path) {
            if let Some((line, text)) = first(&OFF).filter(|_| is_test || f.path.ends_with(".rs")) {
                add(Severity::Medium, "A test was turned off, or turns the others off", &f.path, Some(line), text);
            }
            if let Some((line, text)) = first(&SILENT).filter(|_| !is_test) {
                add(Severity::Low, "The check of the types was silenced", &f.path, Some(line), text);
            }
        }
        if f.what == What::Changed {
            let name = f.path.rsplit('/').next().unwrap_or(&f.path);
            if name.starts_with("tsconfig") && name.ends_with(".json") {
                add(Severity::Medium, "The settings that check the types changed", &f.path, None, String::new());
            }
            if matches!(name, "package.json" | "deno.json") {
                let was: Value =
                    changes::before(cwd, &f.path).await.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                let is: Value =
                    changes::content(cwd, &f.path).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                for (group, script) in
                    [("scripts", "test"), ("scripts", "typecheck"), ("tasks", "test"), ("tasks", "check")]
                {
                    if was[group][script].is_string() && was[group][script] != is[group][script] {
                        add(
                            Severity::Medium,
                            "The command that checks the project changed",
                            &f.path,
                            None,
                            format!("{script}: {} → {}", was[group][script], is[group][script]),
                        );
                    }
                }
            }
        }
    }
    let count = |what: What| changes.files.iter().filter(|f| f.what == what).count();
    let of: Vec<String> = [(What::New, "new"), (What::Deleted, "deleted"), (What::Renamed, "renamed")]
        .iter()
        .filter(|(w, _)| count(*w) > 0)
        .map(|(w, name)| format!("{} {name}", count(*w)))
        .collect();
    let (added, removed) = changes.files.iter().fold((0, 0), |(a, r), f| (a + f.added, r + f.removed));
    let mut seen = plural(changes.files.len(), "file");
    if !of.is_empty() {
        seen += &format!(" ({})", of.join(", "));
    }
    seen += &format!(", +{added} −{removed} lines");
    if !found.is_empty() {
        seen += &format!(" · {} to look at", found.len());
    }
    let state = if found.is_empty() { State::Verified } else { State::Warnings };
    (
        Stage {
            id: StageId::Changes,
            state,
            seen,
            how: "git, against the last commit".into(),
            ms: started.elapsed().as_millis() as u64,
        },
        found,
    )
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a constant pattern")
}

/// The types or the tests: every command of the stage, one after the other.
async fn run(cwd: &Path, plan: &Plan, id: StageId, stop: &watch::Receiver<bool>) -> (Stage, Vec<Finding>) {
    let started = Instant::now();
    let mut stage = Stage::new(id);
    let planned: Vec<&Planned> = plan.commands.iter().filter(|c| c.stage == id).collect();
    let missing: Vec<String> = plan.missing.iter().filter(|(s, _)| *s == id).map(|(_, why)| why.clone()).collect();
    let limit = if id == StageId::Types { TYPES_LIMIT } else { TESTS_LIMIT };
    let mut findings = vec![];
    let mut seen = vec![];
    stage.state = State::NotApplicable;
    for command in &planned {
        if *stop.borrow() {
            break;
        }
        let out = commands::run(cwd, command, limit, told(stop.clone())).await;
        let clean = text::sanitize(&out.text);
        let lines: Vec<&str> = clean.lines().collect();
        let (state, what, found) = if out.cut {
            (State::NotVerified, format!("did not end in {} minutes", limit.as_secs() / 60), vec![])
        } else if matches!(out.code, 126 | 127) {
            (State::NotVerified, format!("could not start: {}", lines.last().unwrap_or(&"")), vec![])
        } else if id == StageId::Types {
            types(cwd, command, out.code, &lines)
        } else {
            tests(command, out.code, &lines)
        };
        stage.state = stage.state.max(state);
        seen.push(if planned.len() > 1 { format!("{}: {what}", command.shown()) } else { what });
        findings.extend(found);
    }
    if !missing.is_empty() {
        stage.state = stage.state.max(State::NotVerified);
    }
    seen.extend(missing);
    stage.seen = if seen.is_empty() { "nothing that changed needs it".into() } else { seen.join(" · ") };
    stage.how = planned.iter().map(|c| c.shown()).collect::<Vec<_>>().join(", ");
    stage.ms = started.elapsed().as_millis() as u64;
    (stage, findings)
}

fn types(cwd: &Path, command: &Planned, code: i32, lines: &[&str]) -> (State, String, Vec<Finding>) {
    if code == 0 {
        return (State::Verified, "0 errors".into(), vec![]);
    }
    let errors = commands::type_errors(lines);
    if errors.is_empty() {
        let last = lines.iter().rev().find(|l| !l.trim().is_empty()).unwrap_or(&"");
        return (State::NotVerified, format!("ended with code {code} and no error of types: {}", last.trim()), vec![]);
    }
    let root = cwd.to_string_lossy().replace('\\', "/");
    let found = errors.iter().take(TOLD).map(|e| {
        let path = e.file.replace('\\', "/");
        let inside = path
            .trim_start_matches('/')
            .strip_prefix(root.trim_start_matches('/'))
            .map(|p| p.trim_start_matches('/').to_string());
        let own = if command.dir.is_empty() { path } else { format!("{}/{path}", command.dir) };
        Finding {
            stage: StageId::Types,
            severity: Severity::High,
            certainty: Certainty::Confirmed,
            blocks: true,
            title: e.message.clone(),
            file: Some(inside.unwrap_or(own)),
            line: Some(e.line),
            evidence: String::new(),
        }
    });
    (State::Failed, plural(errors.len(), "error"), found.collect())
}

fn tests(command: &Planned, code: i32, lines: &[&str]) -> (State, String, Vec<Finding>) {
    let counts = commands::counts(lines);
    let said = counts.map(|c| format!("{} passed, {} failed, {} skipped", c.pass, c.fail, c.skip));
    match counts {
        Some(c) if code == 0 && c.fail == 0 && c.pass > 0 => {
            let state = if c.skip > 0 { State::Warnings } else { State::Verified };
            (state, said.unwrap_or_default(), vec![])
        }
        Some(c) if code == 0 && c.fail == 0 => (State::NotVerified, "no test ran".into(), vec![]),
        None if code == 0 => (State::Warnings, "ended well, but did not say how many tests ran".into(), vec![]),
        _ => {
            let finding = Finding {
                stage: StageId::Tests,
                severity: Severity::High,
                certainty: Certainty::Confirmed,
                blocks: true,
                title: format!("The tests fail: {}", command.shown()),
                file: None,
                line: None,
                evidence: text::tail(&test_runner::failures(lines), 5000).into(),
            };
            (
                State::Failed,
                said.unwrap_or_else(|| format!("ended with code {code} before telling how many tests ran")),
                vec![finding],
            )
        }
    }
}

fn judge(stages: &[Stage], findings: &[Finding]) -> (Verdict, Vec<String>) {
    let name = |id: StageId| format!("{id:?}");
    let of = |state: State| {
        stages
            .iter()
            .filter(move |s| s.state == state)
            .map(move |s| format!("{}: {}", name(s.id), s.seen))
            .collect::<Vec<_>>()
    };
    let (failed, missing, warned) = (of(State::Failed), of(State::NotVerified), of(State::Warnings));
    let open = findings.iter().any(|f| f.blocks && f.certainty == Certainty::Possible);
    let verdict = if !failed.is_empty() {
        Verdict::Rejected
    } else if open {
        Verdict::NeedsReview
    } else if !missing.is_empty() {
        Verdict::Incomplete
    } else if !warned.is_empty() {
        Verdict::ApprovedWithWarnings
    } else {
        Verdict::Approved
    };
    (verdict, [failed, missing.into_iter().map(|m| format!("Not verified. {m}")).collect(), warned].concat())
}

fn file() -> PathBuf {
    paths::state().join("codetrust.jsonl")
}

#[derive(Debug, Serialize)]
pub struct Past {
    /// In its folder, from 1.
    pub number: usize,
    #[serde(flatten)]
    pub check: Check,
    /// What an agent is told.
    pub report: String,
}

/// The checks that were kept, the newest first.
pub fn history() -> Vec<Past> {
    past(jsonl::read(&file()))
}

fn past(all: Vec<Check>) -> Vec<Past> {
    let mut count: HashMap<PathBuf, usize> = HashMap::new();
    let mut all: Vec<Past> = all
        .into_iter()
        .map(|check| {
            let number = count.entry(check.cwd.clone()).or_default();
            *number += 1;
            Past { number: *number, report: report(&check), check }
        })
        .collect();
    all.reverse();
    all.truncate(SHOWN);
    all
}

/// The check for whoever has to correct the code.
pub fn report(check: &Check) -> String {
    let word = match check.verdict {
        Verdict::Approved => "APPROVED",
        Verdict::ApprovedWithWarnings => "APPROVED WITH WARNINGS",
        Verdict::NeedsReview => "NEEDS THE USER: a possible serious flaw, which only a person can confirm or dismiss",
        Verdict::Incomplete => "INCOMPLETE: not everything could be verified",
        Verdict::Rejected => "REJECTED",
    };
    let mut out = vec![format!("CodeTrust: {word}"), String::new()];
    out.extend(check.reasons.iter().filter(|r| r.starts_with("The files changed")).cloned());
    for s in &check.stages {
        let state = match s.state {
            State::Verified => "verified",
            State::Warnings => "warnings",
            State::Failed => "FAILED",
            State::NotVerified => "NOT VERIFIED",
            State::NotApplicable => "not applicable",
        };
        let how = if s.how.is_empty() { String::new() } else { format!(" [{}]", s.how) };
        out.push(format!("- {:?}: {state}. {}{how}", s.id, s.seen));
    }
    for (i, f) in check.findings.iter().enumerate() {
        let place = f
            .file
            .as_ref()
            .map_or(String::new(), |p| format!(" · {p}{}", f.line.map_or(String::new(), |l| format!(":{l}"))));
        out.push(format!("\n{}. {:?}, {:?}: {}{place}", i + 1, f.severity, f.certainty, f.title));
        if !f.evidence.is_empty() {
            out.push(f.evidence.lines().map(|l| format!("   {l}")).collect::<Vec<_>>().join("\n"));
        }
    }
    out.push("\nWhat was not verified is not approved: tell the user so.".into());
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::tests::{commit, run as git, write};

    fn asked() -> Asked {
        Asked { by: By::Agent, request: "add".into(), said: "Done, all tests pass.".into() }
    }

    /// A project whose `npm test` is only this script: no network, no package.
    fn project(test: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        // It must name a runner to be taken as one.
        write(
            dir.path(),
            "package.json",
            &serde_json::json!({"scripts": {"test": format!("node --test && true || true; {test}")}}).to_string(),
        );
        write(dir.path(), "a.js", "1\n");
        commit(dir.path());
        write(dir.path(), "a.js", "2\n");
        dir
    }

    fn command(line: &str) -> Planned {
        Planned { stage: StageId::Tests, dir: String::new(), line: line.into() }
    }

    #[test]
    fn what_the_agent_claims_does_not_change_what_was_seen() {
        let lines = [" RUN  v3", " FAIL  a.test.ts > refunds once", " Tests  1 failed | 4 passed (5)"];
        let (state, seen, found) = tests(&command("npm test"), 1, &lines);
        assert_eq!((state, seen.as_str()), (State::Failed, "4 passed, 1 failed, 0 skipped"));
        let stage = Stage { state, seen, ..Stage::new(StageId::Tests) };
        let (verdict, reasons) = judge(&[stage], &found);
        assert_eq!(verdict, Verdict::Rejected);
        assert!(reasons[0].contains("1 failed") && found[0].evidence.contains("refunds once"));
    }

    #[test]
    fn a_test_only_passed_when_it_ran() {
        let of = |code, line: &str| tests(&command("npm test"), code, &[line]).0;
        assert_eq!(of(0, " Tests  5 passed (5)"), State::Verified);
        assert_eq!(of(0, " Tests  5 passed | 1 skipped (6)"), State::Warnings);
        assert_eq!(of(0, "test result: ok. 0 passed; 0 failed; 0 ignored"), State::NotVerified);
        assert_eq!(of(0, "whatever"), State::Warnings);
        assert_eq!(of(1, " Tests  5 passed (5)"), State::Failed, "it ended badly, whatever it counts");
        assert_eq!(of(1, "SyntaxError"), State::Failed);
    }

    #[test]
    fn a_verdict_is_as_good_as_its_worst_stage() {
        let verdict = |states: &[State]| {
            let all: Vec<Stage> = states.iter().map(|s| Stage { state: *s, ..Stage::new(StageId::Types) }).collect();
            judge(&all, &[]).0
        };
        use State::*;
        assert_eq!(verdict(&[Verified, NotApplicable]), Verdict::Approved);
        assert_eq!(verdict(&[Verified, Warnings]), Verdict::ApprovedWithWarnings);
        assert_eq!(verdict(&[Verified, Warnings, NotVerified]), Verdict::Incomplete);
        assert_eq!(verdict(&[NotVerified, Failed]), Verdict::Rejected);
        let possible = Finding {
            stage: StageId::Security,
            severity: Severity::High,
            certainty: Certainty::Possible,
            blocks: true,
            title: String::new(),
            file: None,
            line: None,
            evidence: String::new(),
        };
        assert_eq!(
            judge(&[Stage { state: Warnings, ..Stage::new(StageId::Security) }], &[possible]).0,
            Verdict::NeedsReview
        );
    }

    #[test]
    fn a_command_that_did_not_check_the_types_is_not_an_error_of_types() {
        let c = Planned { stage: StageId::Types, dir: "ui".into(), line: "tsc".into() };
        assert_eq!(types(Path::new("/w"), &c, 1, &["npm error Missing script"]).0, State::NotVerified);
        let (state, _, found) = types(Path::new("/w"), &c, 2, &["src/a.ts(3,5): error TS1: x"]);
        assert_eq!((state, found[0].file.as_deref()), (State::Failed, Some("ui/src/a.ts")));
        let (.., found) = types(Path::new("/w"), &c, 2, &["TS1 [ERROR]: x", "at file:///w/ui/b.ts:4:1"]);
        assert_eq!((found[0].file.as_deref(), found[0].line), (Some("ui/b.ts"), Some(4)));
    }

    #[tokio::test]
    async fn a_change_that_makes_itself_easier_to_approve_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "package.json", r#"{"scripts":{"test":"vitest"}}"#);
        write(d, "a.test.ts", "it('a')\n");
        write(d, "b.test.ts", "it('b')\n");
        commit(d);
        write(d, "package.json", r#"{"scripts":{"test":"true"}}"#);
        write(d, "a.test.ts", "it.skip('a')\n");
        std::fs::remove_file(d.join("b.test.ts")).unwrap();
        write(d, "c.ts", "const x = y as any;\n");
        let (stage, found) = look(d, &changes::read(d).await.unwrap(), Instant::now()).await;
        let titles: Vec<_> = found.iter().map(|f| f.title.as_str()).collect();
        assert_eq!(stage.state, State::Warnings);
        assert_eq!(
            titles,
            [
                "A test was turned off, or turns the others off",
                "A test was deleted",
                "The check of the types was silenced",
                "The command that checks the project changed"
            ]
        );
    }

    #[tokio::test]
    async fn checks_a_project_from_end_to_end() {
        if std::process::Command::new("npm").arg("--version").output().is_err() {
            return println!("NOT CHECKED: CodeTrust on a project (npm)");
        }
        let (_tx, stop) = watch::channel(false);
        let dir = project("echo '# pass 2'; echo '# fail 1'; exit 1");
        let mut told = vec![];
        let check = check_only(dir.path(), asked(), stop.clone(), |s| told.push(s.id)).await.unwrap();
        assert_eq!(told, [StageId::Changes, StageId::Types, StageId::Tests, StageId::Security]);
        assert_eq!(check.verdict, Verdict::Rejected, "{:?}", check.stages);
        assert_eq!(check.said, "Done, all tests pass.");
        assert!(report(&check).starts_with("CodeTrust: REJECTED"));

        // The test edits what is being checked: nobody knows what was verified.
        let dir = project("echo 3 > a.js; echo '# pass 1'");
        let check = check_only(dir.path(), asked(), stop.clone(), |_| {}).await.unwrap();
        assert!(
            check.verdict == Verdict::Incomplete && check.reasons[0].contains("changed while"),
            "{:?}",
            check.reasons
        );

        git(dir.path(), &["commit", "-qam", "y"]);
        assert!(check_only(dir.path(), asked(), stop, |_| {}).await.unwrap_err().contains("Nothing changed"));
    }

    #[tokio::test]
    async fn stops_when_told() {
        let dir = project("sleep 30");
        let (tx, stop) = watch::channel(false);
        let started = Instant::now();
        let (done, _) = tokio::join!(check_only(dir.path(), asked(), stop, |_| {}), async {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            tx.send(true)
        });
        assert!(done.unwrap_err().contains("Stopped") && started.elapsed() < Duration::from_secs(10));
    }

    #[tokio::test]
    async fn numbers_are_of_each_folder_and_a_check_is_read_back() {
        let one = Check {
            id: "1".into(),
            at: 1,
            ms: 1,
            cwd: "/a".into(),
            by: By::You,
            request: String::new(),
            said: String::new(),
            files: vec![],
            stages: vec![Stage::new(StageId::Types)],
            findings: vec![],
            verdict: Verdict::Incomplete,
            reasons: vec![],
            mark: String::new(),
        };
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("c.jsonl");
        for cwd in ["/a", "/b", "/a"] {
            jsonl::append(&file, &Check { cwd: cwd.into(), ..one.clone() }).unwrap();
        }
        let all = past(jsonl::read(&file));
        assert_eq!(
            all.iter().map(|p| (p.check.cwd.to_str().unwrap(), p.number)).collect::<Vec<_>>(),
            [("/a", 2), ("/b", 1), ("/a", 1)]
        );
        assert_eq!(all[2].check, one);
    }
}
