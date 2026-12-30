//! The tools of the security tab, on a copy of the files that changed: the rest of the project is not what is judged here,
//! and gitleaks would read the commits, where what was just written is not yet.
use crate::changes::{Changes, What, content};
use crate::{Certainty, Finding, Stage, StageId, State};
use phx_security::scanners::ScannerId;
use phx_security::{Event, Severity, run_audit};
use std::path::Path;

/// Where the versions of the dependencies are.
const LOCKS: [&str; 14] = [
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lock",
    "deno.lock",
    "Cargo.lock",
    "poetry.lock",
    "uv.lock",
    "requirements.txt",
    "go.mod",
    "composer.lock",
    "Gemfile.lock",
    "pom.xml",
];

pub async fn check(cwd: &Path, changes: &Changes) -> (Stage, Vec<Finding>) {
    let started = std::time::Instant::now();
    let is_lock = |path: &str| LOCKS.contains(&path.rsplit('/').next().unwrap_or(path));
    let mut stage = Stage::new(StageId::Security);
    let Ok(copy) = tempfile::tempdir() else {
        stage.seen = "no temporary folder to copy the changes to".into();
        return (stage, vec![]);
    };
    let (mut copied, mut locks, mut big) = (0, false, 0);
    for f in changes.files.iter().filter(|f| f.what != What::Deleted) {
        // A lock may be long, and is only read by its own tool.
        let bytes = if is_lock(&f.path) { std::fs::read(cwd.join(&f.path)).ok() } else { content(cwd, &f.path) };
        let Some(bytes) = bytes else {
            big += 1;
            continue;
        };
        let to = copy.path().join(&f.path);
        if to.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok()) && std::fs::write(to, bytes).is_ok() {
            copied += 1;
            locks |= is_lock(&f.path);
        }
    }
    if copied == 0 {
        stage.state = State::NotApplicable;
        stage.seen = "no file to look at".into();
        return (stage, vec![]);
    }
    let mut events = vec![];
    run_audit(copy.path(), |e| events.push(e)).await;
    let (stage, findings) = read(events, changes, locks, big);
    (Stage { ms: started.elapsed().as_millis() as u64, ..stage }, findings)
}

fn read(events: Vec<Event>, changes: &Changes, locks: bool, big: usize) -> (Stage, Vec<Finding>) {
    let asked = |id: ScannerId| id != ScannerId::Deps || locks;
    let mut stage = Stage::new(StageId::Security);
    let (mut findings, mut ran, mut not, mut old) = (vec![], vec![], vec![], 0);
    if big > 0 {
        not.push(format!("{big} files too big, or links"));
    }
    for event in events {
        match event {
            Event::Missing { scanner, finds, install, .. } if asked(scanner) => {
                not.push(format!("{finds}: not looked for, install it with `{install}`"));
            }
            Event::Tool { scanner, note, .. } if asked(scanner) => match note {
                Some(note) => not.push(format!("{}: {note}", tool(scanner))),
                None => ran.push(tool(scanner)),
            },
            Event::Finding { finding: f } => {
                let file = f.file.clone().or_else(|| f.pkg.as_ref()?.manifest.clone()).map(|p| p.replace('\\', "/"));
                let lines = file.as_ref().and_then(|p| changes.lines.get(p));
                let new = match (&f.pkg, f.line) {
                    (Some(pkg), _) => lines.is_none_or(|l| l.values().any(|text| text.contains(&pkg.version))),
                    (None, Some(line)) => lines.is_none_or(|l| l.contains_key(&line)),
                    (None, None) => true,
                };
                if !new {
                    old += 1;
                    continue;
                }
                findings.push(Finding {
                    stage: StageId::Security,
                    severity: f.severity,
                    // The version of a package is a fact; the others are patterns that are often a flaw.
                    certainty: if f.scanner == ScannerId::Deps { Certainty::Confirmed } else { Certainty::Possible },
                    blocks: f.severity <= Severity::High,
                    title: f.title,
                    file,
                    line: f.line,
                    evidence: f.evidence,
                });
            }
            _ => {}
        }
    }
    stage.how = ran.join(", ");
    let mut seen = match findings.len() {
        _ if ran.is_empty() => vec![],
        0 => vec!["nothing found in what changed".into()],
        n => vec![format!("{n} found in what changed")],
    };
    if old > 0 {
        seen.push(format!("{old} in lines that were there before, not counted"));
    }
    stage.state = if findings.iter().any(|f| f.blocks && f.certainty == Certainty::Confirmed) {
        State::Failed
    } else if ran.is_empty() {
        State::NotVerified
    } else if !not.is_empty() || !findings.is_empty() {
        State::Warnings
    } else {
        State::Verified
    };
    seen.extend(not);
    stage.seen = seen.join(" · ");
    (stage, findings)
}

fn tool(id: ScannerId) -> &'static str {
    phx_security::SCANNERS.iter().find(|s| s.id == id).map_or("", |s| s.bin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phx_security::scanners::{Finding as Raw, Pkg};
    use std::collections::BTreeMap;

    fn raw(scanner: ScannerId, line: Option<u32>, version: Option<&str>) -> Event {
        let pkg = version.map(|v| Pkg {
            name: "p".into(),
            version: v.into(),
            manifest: Some("package-lock.json".into()),
            ..Pkg::default()
        });
        Event::Finding {
            finding: Box::new(Raw {
                scanner,
                rule: "r".into(),
                severity: Severity::High,
                title: "t".into(),
                where_: String::new(),
                file: line.map(|_| "a.ts".into()),
                line,
                evidence: "e".into(),
                refs: vec![],
                key: "k".into(),
                message: None,
                confidence: None,
                exploited: false,
                links: vec![],
                pkg,
                affected: None,
                context: None,
                commit: None,
            }),
        }
    }
    fn done(scanner: ScannerId, note: Option<&str>) -> Event {
        Event::Tool { scanner, ms: 1, count: 0, note: note.map(String::from) }
    }
    fn missing(scanner: ScannerId) -> Event {
        Event::Missing { scanner, label: String::new(), finds: "a flaw".into(), install: "get it".into() }
    }
    fn changes() -> Changes {
        let lines = |line: u32, text: &str| BTreeMap::from([(line, text.to_string())]);
        Changes {
            lines: BTreeMap::from([
                ("a.ts".into(), lines(5, "x")),
                ("package-lock.json".into(), lines(9, "\"version\": \"1.2.3\"")),
            ]),
            ..Changes::default()
        }
    }

    #[test]
    fn only_what_the_change_brought_counts() {
        use ScannerId::{Code, Deps};
        let (stage, found) = read(vec![raw(Code, Some(4), None), done(Code, None)], &changes(), false, 0);
        assert!(
            found.is_empty()
                && stage.state == State::Verified
                && stage.seen.contains("1 in lines that were there before")
        );
        let (stage, found) = read(vec![raw(Code, Some(5), None), done(Code, None)], &changes(), false, 0);
        assert_eq!((stage.state, found[0].certainty, found[0].blocks), (State::Warnings, Certainty::Possible, true));
        let (stage, _) = read(vec![raw(Deps, None, Some("1.2.3")), done(Deps, None)], &changes(), true, 0);
        assert_eq!(stage.state, State::Failed, "a version with a known flaw is a fact");
        let (stage, _) = read(vec![raw(Deps, None, Some("9.9.9")), done(Deps, None)], &changes(), true, 0);
        assert_eq!(stage.state, State::Verified);
    }

    #[test]
    fn a_tool_that_did_not_run_is_never_a_success() {
        use ScannerId::{Code, Deps, Secrets};
        let (stage, _) = read(vec![missing(Secrets), missing(Code), missing(Deps)], &changes(), false, 0);
        assert_eq!(stage.state, State::NotVerified);
        assert_eq!(
            stage.seen.matches("not looked for").count(),
            2,
            "no lock changed: nobody asked about the dependencies"
        );
        let (stage, _) = read(vec![done(Secrets, None), done(Code, Some("exited 2: x"))], &changes(), false, 0);
        assert!(stage.state == State::Warnings && stage.seen.contains("semgrep: exited 2: x"), "{}", stage.seen);
    }
}
