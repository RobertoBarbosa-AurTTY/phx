//! `/test`: the project's tests in the logs panel, with a score. The command comes only from a script named exactly `test`:
//! others may reach real environments. Without one, the agent looks for a safe command, which is saved for the folder.
use phx_base::{files, paths};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a constant pattern")
}

fn json(path: PathBuf) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    // deno.jsonc may have comments: whole lines, which is what people write.
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
    serde_json::from_str(&lines.join("\n")).ok()
}

/// The project's own command, in watch mode when its runner has one.
pub fn detect(cwd: &Path) -> Option<String> {
    static RUNNER: LazyLock<Regex> =
        LazyLock::new(|| re(r"\b(bun test|deno test|vitest|jest|mocha|ava|tap|playwright test|node --test)\b"));
    for file in ["deno.json", "deno.jsonc"] {
        if json(cwd.join(file)).is_some_and(|d| d["tasks"]["test"].as_str().is_some_and(|t| t.contains("deno test"))) {
            return Some("deno task test".into());
        }
    }
    let package = json(cwd.join("package.json"))?;
    // Some projects point `test` at the app itself: it must call a test runner.
    let script = package["scripts"]["test"].as_str().filter(|s| RUNNER.is_match(s))?;
    Some(if script.starts_with("bun test") && !script.contains("--watch") {
        format!("{script} --watch")
    } else if cwd.join("bun.lock").exists() || cwd.join("bun.lockb").exists() {
        "bun run test".into()
    } else {
        "npm test".into()
    })
}

/// Watch modes print a banner on every run: only the last one counts.
fn last_run<'a>(lines: &'a [&'a str]) -> &'a [&'a str] {
    static BANNER: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r"^bun test v\d|Watcher (Test started|Restarting|File change detected)|^\s*(RERUN|RUN)\s+v\d|^\s*Determining test suites",
        )
    });
    &lines[lines.iter().rposition(|l| BANNER.is_match(l)).unwrap_or(0)..]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Score {
    pub pass: u32,
    pub fail: u32,
}

/// Of the last run (bun, deno, jest, vitest, cargo); `None` while it goes on.
pub fn score(lines: &[&str]) -> Option<Score> {
    static COUNT: LazyLock<[Regex; 4]> = LazyLock::new(|| {
        [
            r"^\s*(\d+) (pass|fail)\s*$",
            r"(?:ok|FAILED) \| (\d+) passed.*?\| (\d+) failed",
            r"(\d+) passed",
            r"(\d+) failed",
        ]
        .map(re)
    });
    let [bun, deno, passed, failed] = &*COUNT;
    let number = |re: &Regex, line: &str| re.captures(line).and_then(|m| m[1].parse().ok()).unwrap_or(0);
    let mut score: Option<Score> = None;
    for line in last_run(lines) {
        if let Some(m) = bun.captures(line) {
            let n = m[1].parse().unwrap_or(0);
            let s = score.get_or_insert_default();
            if &m[2] == "pass" { s.pass = n } else { s.fail = n }
        } else if let Some(m) = deno.captures(line) {
            score = Some(Score { pass: m[1].parse().unwrap_or(0), fail: m[2].parse().unwrap_or(0) });
        } else if line.trim_start().starts_with("Tests") && (passed.is_match(line) || failed.is_match(line)) {
            score = Some(Score { pass: number(passed, line), fail: number(failed, line) });
        }
    }
    score
}

/// The last run without what passed, for the agent.
pub fn failures(lines: &[&str]) -> String {
    const MAX: usize = 200;
    static PASSED: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(\(pass\)|✓|√)|\.\.\. ok \("));
    let left: Vec<&str> =
        last_run(lines).iter().copied().filter(|l| !l.trim().is_empty() && !PASSED.is_match(l)).collect();
    left[left.len().saturating_sub(MAX)..].join("\n")
}

fn saved_file() -> PathBuf {
    paths::state().join("tests.json")
}

fn load(file: &Path) -> BTreeMap<PathBuf, String> {
    files::read_json(file).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

pub fn saved(cwd: &Path) -> Option<String> {
    load(&saved_file()).remove(cwd)
}

/// Keeps the command of a folder; `None` forgets it.
pub fn save(cwd: &Path, command: Option<String>) -> io::Result<()> {
    save_in(&saved_file(), cwd, command)
}

fn save_in(file: &Path, cwd: &Path, command: Option<String>) -> io::Result<()> {
    let mut all = load(file);
    match command {
        Some(command) => all.insert(cwd.into(), command),
        None => all.remove(cwd),
    };
    files::write(file, serde_json::to_string_pretty(&all)?)
}

const MARK: &str = "TEST_CMD:";

/// What the agent is asked when the project has no `test` script.
pub fn discovery_prompt(cwd: &Path) -> String {
    format!(
        "[/test] This project ({}) has no `test` task/script. Find out how to run its tests safely and give me the command.

Rules (safety over coverage):
1. Look for the test files and the configuration (deno.json, package.json, vitest/jest config, test folders). Do not edit any file.
2. Leave out every test that touches something real: database (sequelize, prisma, knex, mysql, redis), HTTP/API, queues, sending messages/e-mail, and e2e/integration folders. Read the imports when in doubt.
3. If the runner has permissions (Deno), do not use -A: use only --allow-read --allow-env (no network and no writes). Use --env-file only with a file that already exists, and only if the tests need the variables.
4. Include watch mode if the runner has one (--watch).
5. Run the command ONCE, without watch, only if the runner blocks network and writes (Deno without -A); otherwise, do not run it.
6. Answer briefly: what was left out and why, and the score if you ran it. The LAST line must be exactly:
{MARK} <full command, on one line, without backticks>
or, if there are no safe tests: {MARK} none",
        cwd.display()
    )
}

/// The command in the agent's answer; `None` when it found none.
pub fn command_in(answer: &str) -> Option<String> {
    let bare = |s: &str| s.trim_matches(|c: char| c.is_whitespace() || c == '`' || c == '*').to_string();
    let last = answer.lines().rev().map(bare).find_map(|l| l.strip_prefix(MARK).map(bare))?;
    let none =
        last.to_lowercase().strip_prefix("none").is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()));
    (!last.is_empty() && !none).then_some(last)
}

/// A command of Deno that the agent found must keep the network and writes blocked.
pub fn unsafe_deno(command: &str) -> bool {
    static OPEN: LazyLock<Regex> = LazyLock::new(|| re(r"(^|\s)(-A|--allow-(all|net|write|run|ffi|sys))\b"));
    command.split(|c: char| !c.is_alphanumeric()).any(|w| w == "deno") && OPEN.is_match(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(all: &[(&str, &str)]) -> Option<String> {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in all {
            fs::write(dir.path().join(name), text).unwrap();
        }
        detect(dir.path())
    }

    #[test]
    fn only_a_script_named_test_that_calls_a_runner() {
        let package = |test: &str| format!("{{\"scripts\":{{\"test\":\"{test}\"}}}}");
        assert_eq!(found(&[("package.json", &package("bun test"))]).as_deref(), Some("bun test --watch"));
        assert_eq!(found(&[("package.json", &package("jest"))]).as_deref(), Some("npm test"));
        assert_eq!(found(&[("package.json", &package("vitest")), ("bun.lock", "")]).as_deref(), Some("bun run test"));
        assert_eq!(
            found(&[("deno.jsonc", "// x\n{\"tasks\":{\"test\":\"deno test -A\"}}")]).as_deref(),
            Some("deno task test")
        );
        assert_eq!(found(&[("package.json", &package("bun --watch src/app.ts"))]), None);
        assert_eq!(found(&[("deno.json", "{\"tasks\":{\"test:e2e\":\"deno test -A\"}}")]), None);
    }

    #[test]
    fn the_score_is_of_the_last_run() {
        let s = |pass, fail| Some(Score { pass, fail });
        assert_eq!(score(&["bun test v1.4.5", " 3 pass", " 1 fail"]), s(3, 1));
        assert_eq!(score(&["FAILED | 2 passed | 1 failed (12ms)"]), s(2, 1));
        assert_eq!(score(&["Tests:       1 failed, 5 passed, 6 total"]), s(5, 1));
        assert_eq!(score(&["bun test v1", " 0 pass", " 2 fail", "bun test v1", " 2 pass", " 0 fail"]), s(2, 0));
        assert_eq!(score(&["bun test v1", "x.test.ts:"]), None);
    }

    #[test]
    fn failures_without_what_passed_or_older_runs() {
        let out = failures(&["bun test v1", "(fail) old", "bun test v1", "(pass) a", "error: boom", "(fail) b"]);
        assert_eq!(out, "bun test v1\nerror: boom\n(fail) b");
    }

    #[test]
    fn the_command_the_agent_found() {
        assert_eq!(
            command_in("Left out x.\n\nTEST_CMD: deno test --allow-read src/").as_deref(),
            Some("deno test --allow-read src/")
        );
        assert_eq!(command_in("**TEST_CMD:** `bun test --watch`").as_deref(), Some("bun test --watch"));
        assert_eq!(command_in("`TEST_CMD: bun test`").as_deref(), Some("bun test"));
        assert_eq!(command_in("TEST_CMD: none — they all hit the database"), None);
        assert_eq!(command_in("found no tests"), None);
        assert!(discovery_prompt(Path::new("/x")).contains("do not use -A"));
    }

    #[test]
    fn deno_must_stay_closed() {
        assert!(unsafe_deno("deno test -A --watch src/") && unsafe_deno("deno test --allow-read --allow-net src/"));
        assert!(!unsafe_deno("deno test --allow-read --allow-env --env-file=x src/") && !unsafe_deno("bun test -A"));
    }

    #[test]
    fn saved_per_folder() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tests.json");
        save_in(&file, Path::new("/a"), Some("bun test".into())).unwrap();
        save_in(&file, Path::new("/b"), Some("deno test".into())).unwrap();
        save_in(&file, Path::new("/a"), None).unwrap();
        assert_eq!(load(&file).into_iter().collect::<Vec<_>>(), [(PathBuf::from("/b"), "deno test".to_string())]);
    }
}
