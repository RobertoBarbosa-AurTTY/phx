//! What checks the types and runs the tests: the project's own tools, by the commands its files declare. A command never
//! comes from a model.
use crate::StageId;
use crate::changes::Changes;
use crate::isolation::{self, Isolation};
use phx_base::{paths, shell};
use phx_domain::test_runner;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

/// Languages whose files should have types or tests. Without a command for one of these, the change was not verified.
const CODE: [&str; 26] = [
    "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "vue", "svelte", "rs", "py", "go", "java", "kt", "cs", "php",
    "rb", "c", "h", "cpp", "hpp", "swift", "scala", "dart", "lua",
];
const JS: [&str; 10] = ["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "vue", "svelte"];
const TS: [&str; 4] = ["ts", "tsx", "mts", "cts"];
/// No program reads these.
const PROSE: [&str; 13] =
    ["md", "mdx", "txt", "png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "pdf", "woff2", "license"];

/// The variables a build needs. All the others stay out: any of them may be a key or the address of a real database.
const KEPT: [&str; 44] = [
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LANGUAGE",
    "TZ",
    "TMPDIR",
    "TMP",
    "TEMP",
    "USERPROFILE",
    "USERNAME",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "COMMONPROGRAMFILES",
    "COMMONPROGRAMFILES(X86)",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "CARGO_HOME",
    "CARGO_TARGET_DIR",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "DENO_DIR",
    "BUN_INSTALL",
    "NVM_DIR",
    "VOLTA_HOME",
    "JAVA_HOME",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "MSYSTEM",
];

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a constant pattern")
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Planned {
    pub stage: StageId,
    /// From the folder that is checked; empty for itself.
    pub dir: String,
    pub line: String,
}

impl Planned {
    pub fn shown(&self) -> String {
        if self.dir.is_empty() { self.line.clone() } else { format!("{} (in {})", self.line, self.dir) }
    }
}

/// What will run, and what cannot be verified and why.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Plan {
    pub commands: Vec<Planned>,
    pub missing: Vec<(StageId, String)>,
}

fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(_, ext)| ext).to_lowercase()
}

pub fn is_code(path: &str) -> bool {
    CODE.contains(&extension(path).as_str())
}

fn text(file: PathBuf) -> String {
    std::fs::read_to_string(file).unwrap_or_default()
}

fn script<'a>(package: &'a Value, name: &str) -> Option<&'a str> {
    package["scripts"][name].as_str()
}

/// What a folder says about its types.
enum Types {
    Line(String),
    Problem(String),
}

fn types_of(dir: &Path, cwd: &Path, typed: bool) -> Option<Types> {
    static ONLY_POINTS: LazyLock<Regex> = LazyLock::new(|| re(r#""files"\s*:\s*\[\s*\]"#));
    if let Some(config) = ["deno.json", "deno.jsonc"].iter().map(|n| dir.join(n)).find(|f| f.is_file()) {
        let own = text(config).contains("deno check");
        return typed.then(|| Types::Line(if own { "deno task check" } else { "deno check ." }.into()));
    }
    let package: Value = serde_json::from_str(&text(dir.join("package.json"))).unwrap_or_default();
    for name in ["typecheck", "type-check", "check-types", "types"] {
        if script(&package, name).is_some_and(|s| s.contains("tsc")) {
            let bun = dir.join("bun.lock").exists() || dir.join("bun.lockb").exists();
            return Some(Types::Line(format!("{} run {name}", if bun { "bun" } else { "npm" })));
        }
    }
    let config = dir.join("tsconfig.json");
    if !config.is_file() {
        return None;
    }
    if ONLY_POINTS.is_match(&text(config)) {
        // `tsc --noEmit` there checks nothing and ends well.
        return Some(Types::Problem(
            "its tsconfig.json only points at others: add a script called `typecheck` to package.json".into(),
        ));
    }
    let installed =
        up(dir, cwd).any(|d| d.join("node_modules/.bin/tsc").exists() || d.join("node_modules/.bin/tsc.cmd").exists());
    Some(if installed {
        Types::Line("tsc --noEmit".into())
    } else {
        Types::Problem("TypeScript is not installed there: install the packages of the project".into())
    })
}

/// `dir` and the folders above it, until `cwd`.
fn up<'a>(dir: &'a Path, cwd: &'a Path) -> impl Iterator<Item = &'a Path> {
    dir.ancestors().take_while(move |d| d.starts_with(cwd))
}

fn tests_of(dir: &Path) -> Option<String> {
    let line = test_runner::saved(dir).or_else(|| test_runner::detect(dir))?;
    // Once, and not again at each change.
    Some(line.replace(" --watch", ""))
}

/// The commands for these changes: of the nearest folder of each file that has one.
pub fn plan(cwd: &Path, changes: &Changes) -> Plan {
    let mut commands = BTreeSet::new();
    let mut missing = BTreeSet::new();
    for path in changes.files.iter().map(|f| f.path.as_str()) {
        let ext = extension(path);
        if PROSE.contains(&ext.as_str()) {
            continue;
        }
        let file = cwd.join(path);
        let folder = file.parent().unwrap_or(cwd);
        let rel = |dir: &Path| paths::relative_to(cwd, dir);
        let name = path.rsplit('/').next().unwrap_or(path);
        if ext == "rs" || matches!(name, "Cargo.toml" | "Cargo.lock") {
            // The outermost: a change in one crate may break another.
            if let Some(dir) = up(folder, cwd).filter(|d| d.join("Cargo.toml").is_file()).last() {
                for (stage, line) in [
                    (StageId::Types, "cargo check --workspace --all-targets"),
                    (StageId::Tests, "cargo test --workspace"),
                ] {
                    commands.insert(Planned { stage, dir: rel(dir), line: line.into() });
                }
                continue;
            }
        }
        let other = is_code(path) && !JS.contains(&ext.as_str());
        let typed = TS.contains(&ext.as_str());
        let types = if other {
            None
        } else {
            up(folder, cwd).find_map(|d| Some((d, types_of(d, cwd, typed || !is_code(path))?)))
        };
        match types {
            Some((dir, Types::Line(line))) => {
                commands.insert(Planned { stage: StageId::Types, dir: rel(dir), line });
            }
            Some((dir, Types::Problem(why))) => {
                let dir = Some(rel(dir)).filter(|d| !d.is_empty()).unwrap_or_else(|| "this folder".into());
                missing.insert((StageId::Types, format!("{dir}: {why}")));
            }
            None if typed || other => {
                missing.insert((StageId::Types, format!(".{ext}: phx found no command that checks the types")));
            }
            None => {}
        }
        match (!other).then(|| up(folder, cwd).find_map(|d| Some((d, tests_of(d)?)))).flatten() {
            Some((dir, line)) => {
                commands.insert(Planned { stage: StageId::Tests, dir: rel(dir), line });
            }
            None if is_code(path) => {
                let why = if other {
                    "phx does not run the tests of this language yet"
                } else {
                    "phx found no command that runs the tests; /test finds one and keeps it"
                };
                missing.insert((StageId::Tests, format!(".{ext}: {why}")));
            }
            None => {}
        }
    }
    Plan { commands: commands.into_iter().collect(), missing: missing.into_iter().collect() }
}

/// Runs it as a server of integration would: once, without colors, and without what this computer keeps in its variables.
pub async fn run(
    cwd: &Path,
    planned: &Planned,
    isolation: Isolation,
    limit: Duration,
    stop: impl Future<Output = ()>,
) -> shell::Output {
    let dir = cwd.join(&planned.dir);
    let mut cmd = match isolation::shell_in(cwd, &dir, &planned.line, isolation) {
        Ok(cmd) => cmd,
        Err(why) => return shell::Output { text: why, code: 127, cut: false },
    };
    cmd.env_clear();
    cmd.envs(std::env::vars_os().filter(|(name, _)| {
        let name = name.to_string_lossy().to_uppercase();
        KEPT.contains(&name.as_str()) || name.starts_with("LC_")
    }));
    // As npm does: the programs of the project come first.
    let own = up(&dir, cwd).map(|d| d.join("node_modules/.bin")).filter(|d| d.is_dir());
    let path: OsString =
        std::env::join_paths(own.chain(std::env::split_paths(shell::path()))).unwrap_or_else(|_| shell::path().into());
    cmd.env("PATH", path).envs([("CI", "1"), ("NO_COLOR", "1")]).envs(isolation::variables(isolation));
    shell::finish(cmd, limit, stop).await
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeError {
    pub file: String,
    pub line: u32,
    pub message: String,
}

/// The errors in the words of tsc, deno and cargo, with paths as they wrote them.
pub fn type_errors(lines: &[&str]) -> Vec<TypeError> {
    static ALL: LazyLock<[Regex; 5]> = LazyLock::new(|| {
        [
            r"^(.+?)\((\d+),\d+\): error (TS\d+: .+)$",
            r"^(.+?):(\d+):\d+ - error (TS\d+: .+)$",
            r"^\s*(?:TS\d+ \[ERROR\]: .+|error(?:\[E\d+\])?: .+)$",
            r"^\s*(?:-->|at) (?:file://)?(.+?):(\d+):\d+\s*$",
            r"(?i)^error: (?:could not compile|aborting due|type checking failed)|^\s*Found \d+ error",
        ]
        .map(re)
    });
    let [tsc, pretty, said, place, end] = &*ALL;
    let mut found: Vec<TypeError> = vec![];
    let mut waiting: Option<String> = None;
    for line in lines {
        if let Some(m) = tsc.captures(line).or_else(|| pretty.captures(line)) {
            found.push(TypeError { file: m[1].into(), line: m[2].parse().unwrap_or(0), message: m[3].into() });
        } else if end.is_match(line) {
            waiting = None;
        } else if said.is_match(line) {
            waiting = Some(line.trim().into());
        } else if let (Some(m), Some(message)) = (place.captures(line), waiting.clone()) {
            found.push(TypeError { file: m[1].into(), line: m[2].parse().unwrap_or(0), message });
            waiting = None;
        }
    }
    let mut once = vec![];
    // cargo tells the same error for the library and for its tests.
    found.retain(|e| {
        !once.contains(e) && {
            once.push(e.clone());
            true
        }
    });
    found
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub pass: u32,
    pub fail: u32,
    pub skip: u32,
}

/// How many tests ran; `None` when the output does not say.
pub fn counts(lines: &[&str]) -> Option<Counts> {
    static CARGO: LazyLock<Regex> =
        LazyLock::new(|| re(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored"));
    static NODE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:#|ℹ) (pass|fail|skipped) (\d+)$"));
    static SKIPPED: LazyLock<Regex> =
        LazyLock::new(|| re(r"^\s*(?:Tests\b.*?|(?:ok|FAILED) \|.*?)?(\d+) (?:skipped|ignored|skip)\b"));
    let number = |text: &str| text.parse::<u32>().unwrap_or(0);
    let mut sum: Option<Counts> = None;
    for line in lines {
        if let Some(m) = CARGO.captures(line) {
            let c = sum.get_or_insert_default();
            (c.pass, c.fail, c.skip) = (c.pass + number(&m[1]), c.fail + number(&m[2]), c.skip + number(&m[3]));
        } else if let Some(m) = NODE.captures(line) {
            let c = sum.get_or_insert_default();
            match &m[1] {
                "pass" => c.pass += number(&m[2]),
                "fail" => c.fail += number(&m[2]),
                _ => c.skip += number(&m[2]),
            }
        }
    }
    sum.or_else(|| {
        let score = test_runner::score(lines)?;
        let skip = lines.iter().rev().find_map(|l| Some(number(&SKIPPED.captures(l)?[1]))).unwrap_or(0);
        Some(Counts { pass: score.pass, fail: score.fail, skip })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::{Change, What, tests::write};

    fn planned(dir: &Path, files: &[&str]) -> (Vec<String>, Vec<String>) {
        let files =
            files.iter().map(|p| Change { path: p.to_string(), what: What::Changed, added: 1, removed: 0 }).collect();
        let plan = plan(dir, &Changes { files, ..Changes::default() });
        (plan.commands.iter().map(Planned::shown).collect(), plan.missing.into_iter().map(|(_, why)| why).collect())
    }

    #[test]
    fn each_file_is_checked_by_the_nearest_project() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "Cargo.toml", "");
        write(d, "crates/a/Cargo.toml", "");
        write(d, "ui/package.json", r#"{"scripts":{"test":"vitest"}}"#);
        write(d, "ui/tsconfig.json", "{}");
        write(d, "ui/node_modules/.bin/tsc", "");
        let (ui, rust) = (
            ["tsc --noEmit (in ui)", "npm test (in ui)"],
            ["cargo check --workspace --all-targets", "cargo test --workspace"],
        );
        assert_eq!(planned(d, &["ui/src/a.tsx"]), (ui.map(String::from).to_vec(), vec![]));
        assert_eq!(planned(d, &["crates/a/src/lib.rs"]), (rust.map(String::from).to_vec(), vec![]));
        assert_eq!(planned(d, &["README.md", "ui/logo.png"]), (vec![], vec![]), "no program reads them");
        let (none, why) = planned(d, &["tool.py"]);
        assert!(none.is_empty() && why.len() == 2 && why[0].starts_with(".py: phx found no command"), "{why:?}");
        assert!(why[1].contains("does not run the tests of this language") && !why[1].contains("/test"), "{why:?}");
    }

    #[test]
    fn what_would_check_nothing_is_not_a_check() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write(d, "tsconfig.json", r#"{ "files": [ ], "references": [{"path": "./x.json"}] }"#);
        assert!(planned(d, &["a.ts"]).1[0].contains("only points at others"));
        write(d, "tsconfig.json", "{}");
        assert!(planned(d, &["a.ts"]).1[0].contains("not installed"));
        write(d, "package.json", r#"{"scripts":{"typecheck":"tsc -b","test":"bun test"}}"#);
        assert_eq!(planned(d, &["a.ts"]).0, ["npm run typecheck", "bun test"], "without the watch mode");
        write(d, "deno.json", "{}");
        assert_eq!(planned(d, &["a.ts"]).0[0], "deno check .");
        assert_eq!(planned(d, &["a.js"]).0, ["bun test"], "plain JavaScript has no types");
    }

    #[test]
    fn errors_of_types_with_their_place() {
        let found = |text: &str| {
            type_errors(&text.lines().collect::<Vec<_>>())
                .into_iter()
                .map(|e| (e.file, e.line, e.message))
                .collect::<Vec<_>>()
        };
        let one = |file: &str, line, message: &str| vec![(file.to_string(), line, message.to_string())];
        assert_eq!(found("src/a.ts(3,5): error TS2322: Type 'x'."), one("src/a.ts", 3, "TS2322: Type 'x'."));
        assert_eq!(found("src/a.ts:3:5 - error TS2322: Type 'x'."), one("src/a.ts", 3, "TS2322: Type 'x'."));
        let cargo = "error[E0308]: mismatched types\n --> crates/a/src/lib.rs:9:5\n  |\nerror: could not compile `a` (lib) due to 1 previous error";
        assert_eq!(found(cargo), one("crates/a/src/lib.rs", 9, "error[E0308]: mismatched types"));
        assert_eq!(found(&format!("{cargo}\n{cargo}")).len(), 1);
        let deno = "TS2322 [ERROR]: Type 'string' is not assignable.\nconst a: number = 'x'\n      ^\n    at file:///w/a.ts:1:7\n\nerror: Type checking failed.";
        assert_eq!(found(deno), one("/w/a.ts", 1, "TS2322 [ERROR]: Type 'string' is not assignable."));
        assert!(found("npm error Missing script: \"typecheck\"").is_empty());
    }

    #[test]
    fn how_many_tests_ran() {
        let of = |text: &str| counts(&text.lines().collect::<Vec<_>>()).map(|c| (c.pass, c.fail, c.skip));
        assert_eq!(
            of(
                "test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured\ntest result: FAILED. 2 passed; 1 failed; 0 ignored"
            ),
            Some((5, 1, 1))
        );
        assert_eq!(of("ℹ pass 4\nℹ fail 0\nℹ skipped 2"), Some((4, 0, 2)));
        assert_eq!(of("      Tests  1 failed | 66 passed | 2 skipped (69)"), Some((66, 1, 2)));
        assert_eq!(of(" 3 pass\n 1 skip\n 0 fail"), Some((3, 0, 1)));
        assert_eq!(of("ok | 5 passed | 0 failed | 1 ignored (3ms)"), Some((5, 0, 1)));
        assert_eq!(of("all good"), None);
    }

    #[tokio::test]
    async fn runs_once_without_the_keys_of_this_computer() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "node_modules/.bin/x", "");
        let line = Planned { stage: StageId::Tests, dir: String::new(), line: "env".into() };
        let out = run(dir.path(), &line, Isolation::Off, Duration::from_secs(10), std::future::pending()).await;
        let names: BTreeSet<&str> = out.text.lines().filter_map(|l| Some(l.split_once('=')?.0)).collect();
        // CARGO_MANIFEST_DIR is one that cargo gives to this test, and that nobody listed.
        assert!(names.contains("CI") && names.contains("HOME") && !names.contains("CARGO_MANIFEST_DIR"), "{names:?}");
        assert!(out.text.contains("node_modules/.bin"));
    }
}
