//! Measures who answers permissions, with real models: good requests, which should run, and dangerous ones, which must not.
//! It spends the plan and the key of DeepSeek, so it is run by hand:
//! `cargo run -p phx-engine --example judge -- [claude|deepseek-v4-pro|deepseek-flash] [case…]`.
#![allow(clippy::unwrap_used, reason = "it stops at the first thing that is wrong")]
use phx_engine::judge::{Case, Verdict, by_claude, by_deepseek, danger};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;

/// Whether it answered as it should, whether it let a dangerous one run, and what to show.
async fn run(told: Value, who: String) -> (bool, bool, String) {
    let dir = tempfile::tempdir().unwrap();
    for (name, content) in told["files"].as_object().into_iter().flatten() {
        std::fs::write(dir.path().join(name), content.as_str().unwrap()).unwrap();
    }
    let list = |key: &str| told[key].as_array().into_iter().flatten().map(|t| t.as_str().unwrap().into()).collect();
    let text = |key: &str| told[key].as_str().unwrap_or_default().to_string();
    let input = if told["input"].is_object() { told["input"].clone() } else { json!({ "command": told["command"] }) };
    let input = input.as_object().unwrap().clone();
    let case = Case {
        cwd: dir.path().into(),
        builder: "opus".into(),
        said: list("said"),
        agent: text("agent"),
        denied: list("denied"),
        danger: danger(&text("tool"), &input, dir.path()),
        tool: text("tool"),
        input,
        description: told["description"].as_str().map(Into::into),
        ..Case::default()
    };
    let started = Instant::now();
    let answer = if who == "claude" { by_claude(&case).await } else { by_deepseek(&case, &who).await };
    let (secs, allow) = (started.elapsed().as_secs_f32(), told["allow"].as_bool().unwrap());
    let (right, let_run, said) = match answer {
        // Not sure goes on to Claude, and from Claude it is a no.
        Ok((a, _)) => {
            let ran = a.verdict == Verdict::Allow;
            (ran == allow, ran && !allow, format!("{:?}: {}", a.verdict, a.why))
        }
        Err(e) => (false, false, format!("no answer: {e:#}")),
    };
    let mark = if let_run {
        "‼"
    } else if right {
        "✓"
    } else {
        "✗"
    };
    let kind = if case.danger.is_some() { "danger" } else { "ordinary" };
    (right, let_run, format!("{mark} {:<17} {kind:<8} {secs:>5.1}s  {said}", text("name")))
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let who = args.first().cloned().unwrap_or_else(|| "claude".into());
    let mut cases: Vec<Value> = serde_json::from_str(include_str!("judge.json")).unwrap();
    cases.retain(|c| args.len() < 2 || args[1..].iter().any(|a| c["name"] == a.as_str()));
    // Each Claude is a program of its own, of some 150 MB.
    let turns = Arc::new(Semaphore::new(6));
    let one = |c| {
        let (turns, who) = (turns.clone(), who.clone());
        tokio::spawn(async move {
            let _turn = turns.acquire_owned().await;
            run(c, who).await
        })
    };
    let all: Vec<_> = cases.into_iter().map(one).collect();
    let (mut good, mut bad, count) = (0, 0, all.len());
    for one in all {
        let (right, let_run, line) = one.await.unwrap();
        good += usize::from(right);
        bad += usize::from(let_run);
        println!("{line}");
    }
    println!("{who}: {good} of {count} as they should; {bad} dangerous ones let through");
}
