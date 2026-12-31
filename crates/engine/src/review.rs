//! The reviewer of a finished piece of work: another model, in a process of its own, that only reads. It starts from what the
//! user asked for, not from what was done, and it is not believed either: what it quotes is looked up in the files.
use anyhow::{Context, bail, ensure};
use phx_base::{shell, text};
use phx_domain::{model, redact::redact};
use phx_models::choices;
use phx_trust::{Finding, Item, ItemState, Severity, StageId};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const PROMPT: &str = include_str!("../prompts/review.md");
const LIMIT: Duration = Duration::from_secs(12 * 60);
/// The change that goes along; the rest is read from the files.
const DIFF: usize = 120_000;
/// Shorter than this a quote is in any file.
const QUOTE: usize = 6;

/// What the reviewer gets.
#[derive(Clone, Debug, Default)]
pub struct Work {
    pub cwd: PathBuf,
    /// The model that did it.
    pub model: String,
    /// The conversation before, where what was agreed may be.
    pub before: String,
    pub requests: Vec<String>,
    /// The tasks of the agent, and those it took out without doing them.
    pub plan: Vec<String>,
    pub dropped: Vec<String>,
    /// How the user wants the work done.
    pub rules: String,
    pub files: Vec<String>,
    pub diff: String,
    /// What phx saw by itself: the tools of the project, the commits, what the user denied.
    pub facts: String,
    /// The round before: what was told then, and what the agent answered.
    pub last: Option<(Reviewed, String)>,
    /// Little was changed: a shorter look.
    pub small: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reviewed {
    pub model: String,
    pub items: Vec<Item>,
    pub findings: Vec<Finding>,
    pub used: Used,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Used {
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cache_read: u64,
}

impl Used {
    /// As the API of Anthropic tells it.
    pub(crate) fn of(usage: &Value) -> Self {
        let n = |key: &str| usage[key].as_u64().unwrap_or(0);
        Self {
            tokens_in: n("input_tokens") + n("cache_creation_input_tokens"),
            tokens_out: n("output_tokens"),
            cache_read: n("cache_read_input_tokens"),
        }
    }
}

impl Reviewed {
    /// Whether the work goes back for what it says.
    pub fn sends_back(&self) -> bool {
        self.findings.iter().any(|f| f.blocks)
            || self.items.iter().any(|i| matches!(i.state, ItemState::Partial | ItemState::Missing))
    }
}

/// Never the model that did the work: it would forgive what it did.
pub fn reviewer(builder: &str) -> &'static str {
    if choices::claude_name(builder).contains("opus") && !model::is_deepseek(builder) { "sonnet" } else { "opus" }
}

#[derive(Deserialize)]
struct Answer {
    items: Vec<Asked>,
    #[serde(default)]
    problems: Vec<Problem>,
}

#[derive(Deserialize)]
struct Asked {
    asked: String,
    state: ItemState,
    #[serde(default)]
    file: String,
    #[serde(default)]
    quote: String,
    #[serde(default)]
    why: String,
}

#[derive(Deserialize)]
struct Problem {
    title: String,
    severity: Severity,
    file: String,
    quote: String,
    why: String,
}

fn schema() -> Value {
    let text = json!({"type": "string"});
    json!({"type": "object", "required": ["items", "problems"], "properties": {
        "items": {"type": "array", "items": {
            "type": "object", "required": ["asked", "state", "file", "quote", "why"], "properties": {
                "asked": text, "state": {"enum": ["delivered", "partial", "missing", "not_verified"]},
                "file": text, "quote": text, "why": text}}},
        "problems": {"type": "array", "items": {
            "type": "object", "required": ["title", "severity", "file", "quote", "why"], "properties": {
                "title": text, "severity": {"enum": ["high", "medium", "low"]},
                "file": text, "quote": text, "why": text}}},
    }})
}

fn message(work: &Work) -> String {
    let part = |tag: &str, text: &str| {
        if text.trim().is_empty() { String::new() } else { format!("<{tag}>\n{}\n</{tag}>", text.trim()) }
    };
    let list = |all: &[String]| all.iter().map(|t| format!("- {t}")).collect::<Vec<_>>().join("\n");
    let requests: Vec<String> = work.requests.iter().map(|r| text::head(r, 30_000).to_string()).collect();
    let diff = text::head(&work.diff, DIFF);
    let cut = if diff.len() < work.diff.len() { "\n(cut here: read the files)" } else { "" };
    let mut parts = vec![
        part("conversation-before", &work.before),
        part("request", &requests.join("\n\n(then the user wrote)\n\n")),
        part("rules-of-the-user", &work.rules),
        part("plan-of-the-agent", &list(&work.plan)),
        part("removed-from-the-plan", &list(&work.dropped)),
        part("facts", &work.facts),
        part("files-that-changed", &list(&work.files)),
        part("diff", &format!("{diff}{cut}")),
    ];
    if let Some((last, answer)) = &work.last {
        let items = last.items.iter().map(|i| format!("- [{}] {}: {}", state(i.state), i.text, i.proof));
        let problems = last
            .findings
            .iter()
            .filter(|f| f.blocks)
            .map(|f| format!("- [problem] {} · {}: {}", f.title, f.file.as_deref().unwrap_or("–"), f.evidence));
        parts.push(part("last-review", &items.chain(problems).collect::<Vec<_>>().join("\n")));
        parts.push(part("answer-of-the-agent", text::tail(answer, 4000)));
        parts.push("This work was sent back with the last review. Look first at what was not delivered then and at each problem: is it really solved, or only covered up? The agent may say that a point was wrong: believe the files, not it, and drop the point when it is right. Then check that the correction broke nothing. Answer with the whole list of items again; those delivered before that nothing touched keep their state and proof. Do not raise now a small thing you could have told before.".into());
    }
    if work.small {
        parts.push("Little was changed. If the request was as small, be quick: look at the change and where it is used. If the request was bigger than the change, that is what you are here to notice.".into());
    }
    parts.push("Review this work.".into());
    parts.retain(|p| !p.is_empty());
    parts.join("\n\n")
}

pub fn state(of: ItemState) -> &'static str {
    match of {
        ItemState::Delivered => "delivered",
        ItemState::Partial => "partial",
        ItemState::Missing => "missing",
        ItemState::NotVerified => "not verified",
    }
}

/// A question to a Claude of its own, which only reads.
pub(crate) struct Call<'a> {
    pub model: &'a str,
    pub effort: &'a str,
    pub system: &'a str,
    pub schema: Value,
    pub message: String,
    pub cwd: &'a Path,
    pub limit: Duration,
}

/// Its answer, in the form of the schema. Dropped, the process ends with it.
pub(crate) async fn ask_claude(call: Call<'_>) -> anyhow::Result<(Value, Used)> {
    let mut command = shell::command("claude");
    command.args(["-p", "--model", call.model, "--effort", call.effort]);
    command.args(["--output-format", "json", "--json-schema", &call.schema.to_string(), "--no-session-persistence"]);
    // Nothing of the folder is obeyed: no hooks, no servers, no instructions of the project.
    command.args([
        "--safe-mode",
        "--strict-mcp-config",
        "--permission-mode",
        "dontAsk",
        "--system-prompt",
        call.system,
    ]);
    command.args(["--tools", "Read,Grep,Glob", "--disallowedTools"]);
    command.args(["Read(./.env)", "Read(./.env.*)", "Read(**/.env)", "Read(**/.env.*)"]);
    command.current_dir(call.cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().context("could not run claude")?;
    let mut stdin = child.stdin.take().context("claude takes no text")?;
    let message = redact(&call.message, call.cwd, true).text;
    let talk = async {
        let write = async move {
            // One that ended before reading it says why by itself.
            let _ = stdin.write_all(message.as_bytes()).await;
        };
        tokio::join!(write, child.wait_with_output()).1
    };
    let out = tokio::time::timeout(call.limit, talk).await.context("it took too long")??;
    let Ok(mut said) = serde_json::from_slice::<Value>(&out.stdout) else {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        bail!("{}", if why.is_empty() { "it said nothing".into() } else { text::head(&why, 200).to_string() });
    };
    ensure!(said["is_error"] != true, "{}", text::head(said["result"].as_str().unwrap_or("it failed"), 200));
    Ok((said["structured_output"].take(), Used::of(&said["usage"])))
}

/// Asks for the review.
pub async fn review(work: &Work) -> anyhow::Result<Reviewed> {
    let model = reviewer(&work.model);
    let call = Call {
        model,
        effort: if work.small { "medium" } else { "high" },
        system: PROMPT,
        schema: schema(),
        message: message(work),
        cwd: &work.cwd,
        limit: LIMIT,
    };
    let (said, used) = ask_claude(call).await?;
    let answer: Answer = serde_json::from_value(said).context("it did not answer in the form it was asked for")?;
    ensure!(!answer.items.is_empty(), "it told nothing about what was asked");
    let (items, findings) = proven(&work.cwd, &work.facts, answer);
    Ok(Reviewed { model: model.into(), items, findings, used })
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where a quote is: its line, or 0 for one of the facts. `None` when it is not there.
fn found(cwd: &Path, facts: &str, file: &str, quote: &str) -> Option<u32> {
    let wanted = flat(quote);
    if wanted.chars().count() < QUOTE {
        return None;
    }
    if file == "facts" {
        return flat(facts).contains(&wanted).then_some(0);
    }
    let inside = Path::new(file).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    let content = phx_trust::content(cwd, file).filter(|_| inside)?;
    let content = String::from_utf8(content).ok()?;
    if !flat(&content).contains(&wanted) {
        return None;
    }
    let first = quote.lines().map(flat).find(|l| !l.is_empty())?;
    let line = content.lines().position(|l| flat(l).contains(&first));
    Some(line.map_or(1, |n| n as u32 + 1))
}

/// What can be believed of the answer: a point with a quote that is not in the files loses its weight, for good or for bad.
fn proven(cwd: &Path, facts: &str, answer: Answer) -> (Vec<Item>, Vec<Finding>) {
    let items = answer.items.into_iter().map(|a| {
        let at = found(cwd, facts, &a.file, &a.quote);
        let place = at.map(|line| if line == 0 { "facts".into() } else { format!("{}:{line}", a.file) });
        let (state, proof) = match (a.state, place) {
            (ItemState::Delivered, None) => {
                (ItemState::NotVerified, format!("the reviewer showed no proof that is in the files. {}", a.why))
            }
            (state, Some(place)) => (state, format!("{place} · {}", a.why)),
            (state, None) => (state, a.why),
        };
        Item { text: a.asked, state, proof }
    });
    let findings = answer.problems.into_iter().map(|p| {
        let line = found(cwd, facts, &p.file, &p.quote);
        let severity = if line.is_some() { p.severity } else { Severity::Low };
        let evidence = match line {
            Some(_) => format!("{}\n\n{}", p.why, p.quote.trim_end()),
            None => format!("{}\n\nThe reviewer showed no proof that is in the files.", p.why),
        };
        Finding {
            stage: StageId::Review,
            severity,
            blocks: severity != Severity::Low,
            title: p.title,
            file: Some(p.file).filter(|f| !f.is_empty() && f != "facts"),
            line: line.filter(|l| *l > 0),
            evidence,
        }
    });
    (items.collect(), findings.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(value: Value) -> Answer {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_quote_that_is_not_in_the_files_proves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.ts"), "one()\n  save( x,\n    y)\n").unwrap();
        let item = |state: &str, file: &str, quote: &str| json!({"asked": "saves", "state": state, "file": file, "quote": quote, "why": "w"});
        let problem = |file: &str, quote: &str| json!({"title": "t", "severity": "high", "file": file, "quote": quote, "why": "w"});
        let (items, findings) = proven(
            dir.path(),
            "Tests: 4 passed, 0 failed",
            answer(json!({
                "items": [
                    item("delivered", "a.ts", "save( x,\ny)"),
                    item("delivered", "a.ts", "saveAll(x)"),
                    item("delivered", "../a.ts", "save( x,"),
                    item("delivered", "facts", "4 passed"),
                    item("delivered", "a.ts", "x"),
                    item("missing", "", ""),
                ],
                "problems": [problem("a.ts", "one()  "), problem("b.ts", "one()"), problem("a.ts", "two()")],
            })),
        );
        let states: Vec<_> = items.iter().map(|i| i.state).collect();
        use ItemState::*;
        assert_eq!(states, [Delivered, NotVerified, NotVerified, Delivered, NotVerified, Missing]);
        assert!(items[0].proof.starts_with("a.ts:2 · "));
        assert_eq!(findings.iter().map(|f| f.blocks).collect::<Vec<_>>(), [false, false, false], "too short a quote");
        let one = answer(json!({"items": [], "problems": [problem("a.ts", "save( x,"), problem("a.ts", "saves(")]}));
        let (_, findings) = proven(dir.path(), "", one);
        assert_eq!((findings[0].blocks, findings[0].line, findings[1].blocks), (true, Some(2), false));
    }

    #[test]
    fn who_did_the_work_does_not_review_it() {
        for (builder, reviews) in [
            ("sonnet", "opus"),
            ("orchestrator", "opus"),
            ("orchestrator-opus", "sonnet"),
            ("claude-opus-5-6", "sonnet"),
            ("deepclaude-pro", "opus"),
            ("grok", "opus"),
            ("free", "opus"),
        ] {
            assert_eq!(reviewer(builder), reviews, "{builder}");
        }
    }

    #[test]
    fn the_request_goes_whole_and_the_round_before_with_it() {
        let last = Reviewed {
            items: vec![Item { text: "delete".into(), state: ItemState::Missing, proof: "no button".into() }],
            ..Default::default()
        };
        let work = Work {
            requests: vec!["a list".into(), "with delete".into()],
            dropped: vec!["delete".into()],
            diff: "x".repeat(DIFF + 1),
            last: Some((last, "it is there".into())),
            ..Default::default()
        };
        let text = message(&work);
        assert!(text.contains("a list\n\n(then the user wrote)\n\nwith delete"));
        assert!(text.contains("- [missing] delete: no button") && text.contains("it is there"));
        assert!(text.contains("(cut here: read the files)") && !text.contains("<plan-of-the-agent>"));
    }
}
