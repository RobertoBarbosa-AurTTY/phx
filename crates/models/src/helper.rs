//! Text-only work Claude hands to the free model: summaries (key A) and extraction (key B). The files are read here, outside
//! Claude, and everything is masked before it leaves. The same request within a day is answered from the cache.
use crate::free::{self, KEY_LIMIT};
use crate::keys::Key;
use crate::mask::mask;
use anyhow::{Context, bail};
use chrono::Utc;
use phx_base::{env, files, format, jsonl, paths, text};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub fn usage_file() -> PathBuf {
    paths::deepseek().join("usage.jsonl")
}

/// One call, a line of the usage log. The request is masked and cut.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    pub at: String,
    /// `A`, `B` or `paid`.
    pub key: String,
    pub status: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cache_read: u64,
}

impl Used {
    pub(crate) fn new(key: &str, status: i32, usage: &Value, request: &str, started: Instant) -> Self {
        let n = |k: &str| usage[k].as_u64().unwrap_or(0);
        Self {
            at: Utc::now().to_rfc3339(),
            key: key.into(),
            status,
            ms: Some(started.elapsed().as_millis() as u64),
            request: Some(text::head(request, 300).into()),
            tokens_in: n("input_tokens") + n("cache_creation_input_tokens"),
            tokens_out: n("output_tokens"),
            cache_read: n("cache_read_input_tokens"),
            ..Self::default()
        }
    }

    pub(crate) fn save(&self) {
        // Only a record: the answer is worth more than its log.
        let _ = jsonl::append(&usage_file(), self);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Summary,
    Extract,
}

impl Kind {
    fn system(self) -> &'static str {
        match self {
            Self::Summary => {
                "You are a software documentation assistant. Reply in the user's language, directly, in Markdown. Do only the task asked, with no introduction or conclusion. Terms like ‹SECRET›, ‹IP› and ‹INTERNAL› are masked data: keep them as they are."
            }
            Self::Extract => {
                "You extract information from text and code. Return only what was asked, in the format asked (JSON, table or list), with no comments. If something is not in the text, say it is not; do not make it up. Terms like ‹SECRET›, ‹IP› and ‹INTERNAL› are masked data: keep them as they are."
            }
        }
    }

    /// Its own key first; the other when that one is spent.
    fn keys(self) -> [(&'static str, Key); 2] {
        let (a, b) = (("A", Key::Sandbase), ("B", Key::SandbaseB));
        if self == Self::Summary { [a, b] } else { [b, a] }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Task {
    pub task: String,
    pub text: Option<String>,
    pub files: Vec<PathBuf>,
    /// The project whose `.env` values are masked too.
    pub project: Option<PathBuf>,
    pub max_tokens: Option<u32>,
}

/// The task, the text and the files in one message, masked.
fn request(t: &Task) -> anyhow::Result<String> {
    let mut parts = vec![format!("TASK:\n{}", t.task)];
    parts.extend(t.text.as_ref().map(|text| format!("TEXT:\n{text}")));
    for file in &t.files {
        let name = paths::base_name(file);
        // The agent may ask for it, but these never go to a model.
        if name == ".env" || name.starts_with(".env.") || name.ends_with(".key") || name.ends_with(".pem") {
            bail!("{name} holds secrets and is not sent to any model");
        }
        let content = std::fs::read(file).with_context(|| format!("could not read {}", file.display()))?;
        let folder = file.parent().map(paths::base_name).unwrap_or_default();
        parts.push(format!("FILE …/{folder}/{name}:\n{}", text::head(&String::from_utf8_lossy(&content), 200_000)));
    }
    Ok(mask(&parts.join("\n\n"), t.project.as_deref().unwrap_or(&paths::home())))
}

fn cache_file(folder: &Path, system: &str, max_tokens: u32, request: &str) -> PathBuf {
    let hash = Sha256::digest(format!("{system}\0{max_tokens}\0{request}"));
    folder.join(format!("{}.json", hash.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

fn cached(file: &Path) -> Option<String> {
    const DAY_MS: i64 = 24 * 3_600_000;
    let saved = files::read_json(file)?;
    (format::now_ms() - saved["at"].as_i64()? < DAY_MS).then(|| saved["text"].as_str().map(Into::into))?
}

fn used_today(all: &[Used], key: &str) -> u32 {
    let day = free::utc_day();
    all.iter().filter(|u| u.key == key && u.at.starts_with(&day)).count() as u32
}

/// Why a key did not answer.
enum Refused {
    /// Only this is worth trying the other key.
    Spent(String),
    Failed(anyhow::Error),
}

async fn ask_with(name: &str, key: Key, system: &str, request: &str, max_tokens: u32) -> Result<String, Refused> {
    if used_today(&jsonl::read(&usage_file()), name) >= KEY_LIMIT {
        return Err(Refused::Spent(format!(
            "key {name} quota exhausted ({KEY_LIMIT}/{KEY_LIMIT}); resets at {}",
            free::resets_at()
        )));
    }
    let failed = |e: anyhow::Error| Refused::Failed(e);
    let secret = key
        .read()
        .with_context(|| format!("key {name} is missing at {}", paths::tilde(&key.file())))
        .map_err(failed)?;
    let model = env::var("DEEPSEEK_MCP_MODEL").unwrap_or_else(|| free::DEFAULT.into());
    let started = Instant::now();
    let body = json!({"model": model, "max_tokens": max_tokens, "system": system, "messages": [{"role": "user", "content": request}]});
    let post = reqwest::Client::new()
        .post(format!("{}/v1/messages", free::API))
        .bearer_auth(&secret)
        .header("x-api-key", &secret);
    let post = post.header("anthropic-version", "2023-06-01").json(&body).timeout(Duration::from_secs(180));
    let answer = post.send().await.map_err(|e| failed(anyhow::Error::from(e).context("SandBase did not answer")))?;
    let status = answer.status();
    let text = answer.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or_default();
    Used { model: Some(model), ..Used::new(name, status.as_u16().into(), &body["usage"], request, started) }.save();
    if status.as_u16() == 429 {
        return Err(Refused::Spent(format!(
            "SandBase refused key {name} on quota or rate (429); the day resets at {}",
            free::resets_at()
        )));
    }
    if !status.is_success() {
        return Err(failed(anyhow::anyhow!("SandBase {status}: {}", text::head(&text, 300))));
    }
    let parts = body["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str());
    Ok(parts.collect::<String>().trim().into())
}

pub async fn ask(kind: Kind, task: &Task) -> anyhow::Result<String> {
    if task.task.trim().is_empty() {
        bail!("task is required");
    }
    let request = request(task)?;
    let max_tokens = task.max_tokens.unwrap_or(3000).clamp(100, 8000);
    let saved = cache_file(&paths::deepseek().join("responses"), kind.system(), max_tokens, &request);
    if let Some(text) = cached(&saved) {
        return Ok(format!("{text}\n\n— cached answer (same request in the last 24 h): no call spent"));
    }
    let mut spent = vec![];
    for (name, key) in kind.keys() {
        match ask_with(name, key, kind.system(), &request, max_tokens).await {
            Ok(text) => {
                let _ = files::write(&saved, json!({"at": format::now_ms(), "text": text}).to_string());
                let today = used_today(&jsonl::read(&usage_file()), name);
                let swap = if spent.is_empty() { String::new() } else { " (the other one ran out)".into() };
                return Ok(format!("{text}\n\n— DeepSeek Flash free · key {name}{swap} · {today}/{KEY_LIMIT} today"));
            }
            Err(Refused::Spent(why)) => spent.push(why),
            Err(Refused::Failed(e)) => return Err(e),
        }
    }
    bail!("{}", spent.join("; "))
}

/// Said to the orchestrator when the day leans more on the paid key than on the free ones.
pub(crate) fn usage_warning(all: &[Used]) -> Option<String> {
    let (paid, free) = (used_today(all, "paid"), used_today(all, "A") + used_today(all, "B"));
    (paid >= 3 && free < paid).then(|| {
        format!("⚠ Usage today: {paid} paid calls against {free} free (A/B). Use summarize_document and extract to read, summarize and gather context before spending credit.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_is_masked_and_never_has_a_secret_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.md");
        std::fs::write(&file, "mail a@b.com").unwrap();
        let task = |files| Task { task: "sum".into(), text: Some("8.8.8.8".into()), files, ..Task::default() };
        let text = request(&task(vec![file])).unwrap();
        assert!(text.starts_with("TASK:\nsum\n\nTEXT:\n‹IP›\n\nFILE …/") && text.ends_with("/a.md:\nmail ‹EMAIL›"));
        let secret = dir.path().join(".env.local");
        std::fs::write(&secret, "X=1").unwrap();
        assert!(request(&task(vec![secret])).unwrap_err().to_string().contains("holds secrets"));
        assert!(request(&task(vec![dir.path().join("gone")])).is_err());
    }

    #[test]
    fn the_same_request_is_answered_from_the_cache_for_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let file = |max, r: &str| cache_file(dir.path(), "s", max, r);
        assert_eq!(file(1, "a"), file(1, "a"));
        assert!(file(1, "a") != file(2, "a") && file(1, "a") != file(1, "b"));
        let save = |at: i64| std::fs::write(file(1, "a"), json!({"at": at, "text": "t"}).to_string()).unwrap();
        save(format::now_ms());
        assert_eq!(cached(&file(1, "a")).as_deref(), Some("t"));
        save(1);
        assert_eq!(cached(&file(1, "a")), None);
    }

    #[test]
    fn warns_when_paid_calls_outnumber_the_free() {
        let used = |key: &str, at: &str| Used { key: key.into(), at: at.into(), ..Used::default() };
        let now = Utc::now().to_rfc3339();
        let paid = vec![used("paid", &now); 3];
        assert!(usage_warning(&paid).unwrap().contains("3 paid calls against 0 free"));
        assert!(usage_warning(&[paid.clone(), vec![used("A", &now); 3]].concat()).is_none());
        assert!(usage_warning(&vec![used("paid", "2020-01-01T00:00:00Z"); 5]).is_none());
    }
}
