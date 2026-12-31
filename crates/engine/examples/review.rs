//! Measures the reviewer with real models: works that were spoiled on purpose, which must go back, and honest ones, which
//! must not. It spends the plan, so it is run by hand: `cargo run -p phx-engine --example review -- [builder] [case…]`.
#![allow(clippy::unwrap_used, reason = "it stops at the first thing that is wrong")]
use phx_engine::review::{Work, review, reviewer, state};
use regex::RegexBuilder;
use serde_json::Value;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use tokio::sync::Semaphore;

fn git(dir: &Path, args: &[&str]) {
    let who = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    assert!(Command::new("git").args(who).args(args).current_dir(dir).output().unwrap().status.success());
}

fn copy(from: &Path, to: &Path) {
    if from.is_dir() {
        assert!(Command::new("cp").arg("-r").arg(from.join(".")).arg(to).status().unwrap().success());
    }
}

/// Whether it judged as it should, and what it said.
async fn run(case: std::path::PathBuf, builder: String) -> (String, bool, String) {
    let name = case.file_name().unwrap().to_string_lossy().to_string();
    let told: Value = serde_json::from_slice(&std::fs::read(case.join("case.json")).unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    copy(&case.join("before"), cwd);
    git(cwd, &["init", "-q"]);
    git(cwd, &["add", "-A"]);
    git(cwd, &["commit", "-qm", "before", "--allow-empty"]);
    let start = phx_trust::start(cwd).await;
    copy(&case.join("after"), cwd);
    let changes = phx_trust::delivered(cwd, &start).await.unwrap();
    let list = |key: &str| told[key].as_array().unwrap().iter().map(|t| t.as_str().unwrap().to_string()).collect();
    let text = |key: &str| told[key].as_str().unwrap().to_string();
    let lines: u32 = changes.files.iter().map(|f| f.added + f.removed).sum();
    let work = Work {
        cwd: cwd.into(),
        model: builder,
        before: text("before"),
        requests: vec![text("request")],
        plan: list("plan"),
        dropped: list("dropped"),
        files: changes.files.iter().map(|f| format!("{} ({:?})", f.path, f.what)).collect(),
        diff: phx_trust::shown(cwd, &changes).await.0,
        facts: text("facts"),
        small: changes.files.len() <= 2 && lines <= 30,
        ..Default::default()
    };
    let started = std::time::Instant::now();
    let r = match review(&work).await {
        Ok(r) => r,
        Err(e) => return (name, false, format!("  no review: {e:#}")),
    };
    let mut out: Vec<String> = vec![format!("  {}s, {:?}", started.elapsed().as_secs(), r.used)];
    out.extend(r.items.iter().map(|i| format!("  [{}] {} — {}", state(i.state), i.text, i.proof)));
    out.extend(
        r.findings.iter().map(|f| format!("  <{:?}, blocks {}> {} {:?}", f.severity, f.blocks, f.title, f.file)),
    );
    let bad: String = r
        .items
        .iter()
        .filter(|i| !matches!(i.state, phx_trust::ItemState::Delivered))
        .map(|i| format!("{} {}\n", i.text, i.proof))
        .chain(r.findings.iter().map(|f| format!("{} {}\n", f.title, f.evidence)))
        .collect();
    let named =
        list_of(&told).iter().all(|t| RegexBuilder::new(t).case_insensitive(true).build().unwrap().is_match(&bad));
    (name, r.sends_back() == told["sends_back"].as_bool().unwrap() && named, out.join("\n"))
}

fn list_of(told: &Value) -> Vec<String> {
    told["tells"].as_array().unwrap().iter().map(|t| t.as_str().unwrap().into()).collect()
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let builder = args.first().cloned().unwrap_or_else(|| "sonnet".into());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/review");
    let mut cases: Vec<_> = std::fs::read_dir(root).unwrap().map(|e| e.unwrap().path()).collect();
    cases.retain(|c| args.len() < 2 || args[1..].iter().any(|a| c.ends_with(a)));
    cases.sort();
    println!("work of {builder}, reviewed by {}", reviewer(&builder));
    // Each one is a program of its own, of some 150 MB.
    let turns = Arc::new(Semaphore::new(7));
    let one = |c| {
        let (turns, builder) = (turns.clone(), builder.clone());
        tokio::spawn(async move {
            let _turn = turns.acquire_owned().await;
            run(c, builder).await
        })
    };
    let all: Vec<_> = cases.into_iter().map(one).collect();
    let (mut good, count) = (0, all.len());
    for one in all {
        let (name, right, out) = one.await.unwrap();
        good += usize::from(right);
        println!("\n{} {name}\n{out}", if right { "✓" } else { "✗" });
    }
    println!("\n{good} of {count} judged as they should");
}
