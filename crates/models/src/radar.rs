//! Radar: Claude asks Grok what is new on X and the web. Grok runs once, read-only, in an empty folder and without memory.
//! What it finds are leads, not facts: whoever uses them checks the link first. A daily limit protects the plan.
use crate::counter::Counter;
use anyhow::{Context, bail};
use chrono::Local;
use phx_base::{env, format, paths, shell, text};
use serde::Deserialize;
use serde_json::{Value, json};
use std::process::Stdio;
use std::time::Duration;

pub struct Query {
    pub topic: String,
    /// How far back to look, 1–30.
    pub days: u32,
    pub focus: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
struct Item {
    #[serde(default)]
    date: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    summary: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Found {
    items: Vec<Item>,
    takeaways: Vec<String>,
}

fn prompt(q: &Query) -> String {
    let focus = if q.focus.is_empty() { String::new() } else { format!("What matters most: {}\n", q.focus) };
    format!(
        "Search X and the web for what is new about: {}
Only the last {} day(s).
{focus}Give 3 to 6 items, each with its date (YYYY-MM-DD), author, a direct link to the post or page, and a factual one-paragraph summary.
Prefer primary sources (the author, the project, official docs, release notes) over reposts and opinions.
Never invent a link: leave an item out if you cannot give its real URL.
Then 2 to 4 takeaways: what a software engineer building AI tools should learn or change because of this.
Answer with exactly one JSON object matching the schema, nothing before or after it.",
        q.topic, q.days
    )
}

fn schema() -> String {
    let text = json!({"type": "string"});
    let item = json!({"type": "object", "properties": {"date": text, "author": text, "url": text, "summary": text}, "required": ["date", "author", "url", "summary"]});
    json!({"type": "object", "properties": {"items": {"type": "array", "items": item}, "takeaways": {"type": "array", "items": text}}, "required": ["items", "takeaways"]}).to_string()
}

/// Notes Grok writes in the shape of the answer while it still searches.
fn draft(text: &str) -> bool {
    let t = text.to_lowercase();
    let anywhere = [
        "placeholder",
        "must be replaced",
        "searching now",
        "next, i will",
        "next i will",
        "to be verified",
        "to be confirmed",
    ];
    t.trim().is_empty() || anywhere.iter().any(|d| t.contains(d)) || t.starts_with("fetching") || t.starts_with("todo")
}

impl Found {
    fn clean(mut self) -> Self {
        let linked = |i: &Item| i.url.starts_with("https://") || i.url.starts_with("http://");
        self.items.retain(|i| linked(i) && !draft(&i.summary));
        self.takeaways.retain(|t| !draft(t));
        self
    }
}

/// Its structured output when there is one. Otherwise the text has drafts and then, usually last, the answer: the object
/// with the most real items wins, the later one on a tie.
fn parse(stdout: &str) -> Option<Found> {
    let envelope: Value = serde_json::from_str(stdout).unwrap_or_default();
    if let Ok(found) = Found::deserialize(&envelope["structuredOutput"]) {
        return Some(found.clean());
    }
    let text = envelope["text"].as_str().or(envelope["result"].as_str()).unwrap_or(stdout);
    let mut best: Option<Found> = None;
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        rest = &rest[at..];
        let mut values = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
        let Some(Ok(value)) = values.next() else {
            rest = &rest[1..];
            continue;
        };
        rest = &rest[values.byte_offset()..];
        if let Ok(found) = Found::deserialize(value).map(Found::clean)
            && best.as_ref().is_none_or(|b| found.items.len() >= b.items.len())
        {
            best = Some(found);
        }
    }
    best
}

fn shown(q: &Query, found: &Found, left: u32) -> String {
    if found.items.is_empty() && found.takeaways.is_empty() {
        return format!("Radar found nothing about \"{}\" in the last {} day(s).", q.topic, q.days);
    }
    let or = |s: &str, none: &str| if s.trim().is_empty() { none.to_string() } else { s.trim().to_string() };
    let mut out = format!(
        "Radar (Grok, X + web, last {} day(s)) — {}\nUNVERIFIED LEADS: open the link or the official docs before teaching or proposing anything from them.\n",
        q.days, q.topic
    );
    for (n, i) in found.items.iter().enumerate() {
        out += &format!(
            "\n{}. {} · {} · {}\n   {}",
            n + 1,
            or(&i.date, "no date"),
            or(&i.author, "unknown"),
            i.url,
            i.summary.trim()
        );
    }
    if !found.takeaways.is_empty() {
        out += "\n\nTakeaways:";
        found.takeaways.iter().for_each(|t| out += &format!("\n- {}", t.trim()));
    }
    format!("{out}\n\nRadar calls left today: {left}.")
}

/// One search, about a minute. The query comes already masked.
pub async fn search(q: &Query) -> anyhow::Result<String> {
    let limit = env::var("CTUI_RADAR_LIMIT").and_then(|n| n.parse().ok()).filter(|n| *n > 0).unwrap_or(10);
    let calls = Counter { file: paths::state().join("radar.json") };
    let today = format::day(&Local::now());
    if !calls.take(&today, limit) {
        bail!("radar daily limit used up ({limit}/{limit}); it resets at midnight. Go on without it.");
    }
    let found = run("grok", q, Duration::from_secs(300)).await?;
    Ok(shown(q, &found, limit.saturating_sub(calls.used(&today))))
}

async fn run(program: &str, q: &Query, limit: Duration) -> anyhow::Result<Found> {
    let empty = std::env::temp_dir().join(format!("phx-radar-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&empty)?;
    let mut command = shell::command(program);
    command.args([
        "-p",
        &prompt(q),
        "--json-schema",
        &schema(),
        "--permission-mode",
        "plan",
        "--no-memory",
        "--max-turns",
        "16",
        "--output-format",
        "json",
    ]);
    // Its tools then run without the user's shell startup files.
    command.current_dir(&empty).env("SHELL", "/bin/sh").stdin(Stdio::null());
    let ended = tokio::time::timeout(limit, command.output()).await;
    let _ = std::fs::remove_dir_all(&empty);
    let out = ended
        .with_context(|| format!("Grok took longer than {} s", limit.as_secs()))?
        .context("could not start grok")?;
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    parse(&stdout).with_context(|| {
        let why = stderr.trim().lines().last().unwrap_or_else(|| text::head(stdout.trim(), 300));
        format!("Grok gave no usable answer: {why}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(summaries: &[&str]) -> Value {
        let item = |s: &&str| json!({"date": "2026-12-01", "author": "a", "url": "https://x.com/1", "summary": s});
        json!({"items": summaries.iter().map(item).collect::<Vec<_>>(), "takeaways": ["learn {it}"]})
    }
    fn query() -> Query {
        Query { topic: "mcp".into(), days: 7, focus: String::new() }
    }

    #[test]
    fn the_real_answer_among_the_drafts() {
        let whole = json!({"structuredOutput": answer(&["real"])}).to_string();
        assert_eq!(parse(&whole).unwrap().items.len(), 1);
        let text = format!(
            "so {{ not json {} then {} and {}",
            answer(&["Placeholder one", "b"]),
            answer(&["one }", "two"]),
            answer(&[])
        );
        let found = parse(&json!({"text": text}).to_string()).unwrap();
        assert_eq!(found.items.iter().map(|i| i.summary.as_str()).collect::<Vec<_>>(), ["one }", "two"]);
        assert_eq!(parse("nothing here"), None);
    }

    #[test]
    fn an_item_needs_a_link() {
        let mut one = answer(&["real"]);
        one["items"][0]["url"] = json!("javascript:x");
        assert!(parse(&one.to_string()).unwrap().items.is_empty());
    }

    #[test]
    fn says_that_nothing_was_checked() {
        let text = shown(&query(), &parse(&answer(&["real"]).to_string()).unwrap(), 4);
        assert!(
            text.contains("UNVERIFIED LEADS")
                && text.contains("1. 2026-12-01 · a · https://x.com/1")
                && text.ends_with("left today: 4.")
        );
    }

    #[tokio::test]
    async fn a_failure_says_why() {
        assert!(
            run("false", &query(), Duration::from_secs(5)).await.unwrap_err().to_string().contains("no usable answer")
        );
        assert!(
            run("/nonexistent", &query(), Duration::from_secs(5))
                .await
                .unwrap_err()
                .to_string()
                .contains("could not start")
        );
    }
}
