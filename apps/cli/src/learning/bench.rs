//! Runs the fixed tasks on each model and writes down every execution. Claude uses the plan (its cost is shown at the price of
//! the API), DeepSeek is paid, and Ollama is free; a local model that does not fit in the free memory is skipped.
//!
//! An execution that could not happen (no key, the model is down) is told and not written: it says nothing about the model.
use super::tasks::{SET, TASKS, Task, can_run_code};
use super::{Kind, Row, bench_file};
use anyhow::{Context, Result, anyhow, bail, ensure};
use chrono::{SecondsFormat, Utc};
use phx_base::{env, jsonl, shell, text};
use phx_domain::model;
use phx_domain::session::ModelTokens;
use phx_models::{deepseek, keys::Key, proxy};
use phx_pages::library;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const SYSTEM: &str = "Responda em português, de forma direta, seguindo exatamente o formato pedido.";
const LIMIT: Duration = Duration::from_secs(5 * 60);

pub struct Options {
    pub models: Vec<String>,
    pub reps: u32,
    /// Empty: all of them.
    pub tasks: Vec<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self { models: vec!["sonnet".into()], reps: 5, tasks: vec![] }
    }
}

impl Options {
    /// `--models a,b --reps 5 --tasks id,id`
    pub fn read(args: &[String]) -> Result<Self> {
        let mut o = Self::default();
        for pair in args.chunks(2) {
            let [name, value] = pair else { bail!("{} needs a value", pair[0]) };
            let list = || value.split(',').map(str::trim).filter(|v| !v.is_empty()).map(String::from).collect();
            match name.as_str() {
                "--models" => o.models = list(),
                "--tasks" => o.tasks = list(),
                "--reps" => o.reps = value.parse().unwrap_or(0),
                _ => bail!("unknown option: {name}"),
            }
        }
        ensure!((1..=20).contains(&o.reps), "--reps takes a number from 1 to 20");
        Ok(o)
    }
}

/// `say` gets each line of progress. The last one is the result, or what failed.
pub async fn run(o: &Options, say: impl Fn(String)) -> Result<String> {
    let mut tasks: Vec<&Task> =
        TASKS.iter().filter(|t| o.tasks.is_empty() || o.tasks.iter().any(|w| w == t.id)).collect();
    if !can_run_code() {
        say("! code tasks skipped: they need bubblewrap (bwrap) and Bun".into());
        tasks.retain(|t| t.kind != Kind::Code);
    }
    if library::mcp_server().is_none() {
        say("! book tasks skipped: the library is not installed".into());
        tasks.retain(|t| t.kind != Kind::Books);
    }
    ensure!(!tasks.is_empty(), "no task to run");
    let folder = tempfile::Builder::new().prefix("phx-bench-").tempdir()?;
    let mut prompts = HashMap::new();
    for task in &tasks {
        let mut prompt = task.prompt.to_string();
        if let Some(query) = task.search {
            say(format!("searching the books for {}…", task.id));
            prompt = format!("Trechos dos livros:\n\n{}\n\n{prompt}", library::passages(query).await?);
        }
        prompts.insert(task.id, prompt);
    }
    let run = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let (mut problem, mut result) = (None, String::new());
    for model in &o.models {
        if let Some(name) = local(model)
            && let Err(why) = fits(name).await
        {
            say(format!("! {model} skipped: {why}"));
            problem = Some(why);
            continue;
        }
        let (mut right, mut done, mut spent) = (0, 0, 0.0);
        for task in &tasks {
            let mut marks = String::new();
            for rep in 1..=o.reps {
                let started = Instant::now();
                match ask(model, &prompts[task.id], folder.path()).await {
                    Ok((answer, cost_usd)) => {
                        let ok = task.is_right(&answer).await;
                        let row = Row {
                            at: Utc::now(),
                            set: SET,
                            run: run.clone(),
                            rep,
                            task: task.id.into(),
                            kind: task.kind,
                            model: model.clone(),
                            ok,
                            cost_usd,
                            ms: started.elapsed().as_millis() as u64,
                        };
                        jsonl::append(&bench_file(), &row).context("could not write the result")?;
                        (right, done, spent) = (right + u32::from(ok), done + 1, spent + cost_usd);
                        marks.push(if ok { '✓' } else { '✗' });
                    }
                    Err(why) => {
                        marks.push('!');
                        problem = Some(why.context(task.id));
                    }
                }
                say(format!("{model} · {} {marks}", task.id));
            }
        }
        if let Some(share) = (100 * right).checked_div(done) {
            result = format!("{model}: {right}/{done} right ({share}%) · ${spent:.4}");
            say(result.clone());
        }
    }
    problem.map_or(Ok(result), Err)
}

/// The answer, and what it cost.
async fn ask(model: &str, prompt: &str, cwd: &Path) -> Result<(String, f64)> {
    match local(model) {
        Some(name) => ask_ollama(name, prompt).await.map(|answer| (answer, 0.0)),
        None => ask_claude(model, prompt, cwd).await,
    }
}

async fn ask_claude(model: &str, prompt: &str, cwd: &Path) -> Result<(String, f64)> {
    #[derive(Deserialize)]
    struct Reply {
        #[serde(default)]
        is_error: bool,
        result: Option<String>,
        #[serde(default)]
        total_cost_usd: f64,
        #[serde(default, rename = "modelUsage")]
        usage: HashMap<String, ModelTokens>,
    }
    let paid = model::is_deepseek(model);
    let mut command = shell::command("claude");
    command.args(["-p", "--output-format", "json", "--effort", "low", "--tools", "", "--strict-mcp-config"]);
    command.args(["--setting-sources", "", "--no-session-persistence", "--system-prompt", SYSTEM, "--model"]);
    if paid {
        ensure!(Key::Deepseek.read().is_some(), "no DeepSeek key: use /deepseek in phx");
        command.arg(deepseek::api_name(model)).envs(proxy::deepseek_env(model).await?);
    } else {
        command.arg(model);
    }
    command.current_dir(cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let run = async {
        let mut child = command.spawn()?;
        if let Some(mut input) = child.stdin.take() {
            input.write_all(prompt.as_bytes()).await?;
        }
        child.wait_with_output().await
    };
    let out = tokio::time::timeout(LIMIT, run).await.context("it took too long")?.context("claude")?;
    let said = String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr });
    let short = |t: &str| text::tail(t.trim(), 300).to_string();
    let reply: Reply = serde_json::from_slice(&out.stdout).map_err(|_| anyhow!("claude: {}", short(&said)))?;
    let answer = reply.result.unwrap_or_default();
    ensure!(
        !reply.is_error && !answer.is_empty(),
        "claude: {}",
        if answer.is_empty() { "no answer".into() } else { short(&answer) }
    );
    let cost = if paid { deepseek::cost(&reply.usage, Utc::now()) } else { reply.total_cost_usd };
    Ok((answer, cost))
}

// ---- Ollama, on this computer

fn local(model: &str) -> Option<&str> {
    model.strip_prefix("ollama:")
}

fn ollama(path: &str) -> String {
    let host = env::var("OLLAMA_HOST").filter(|h| h.starts_with("http"));
    format!("{}{path}", host.as_deref().unwrap_or("http://127.0.0.1:11434"))
}

async fn ask_ollama(name: &str, prompt: &str) -> Result<String> {
    let messages = json!([{"role": "system", "content": SYSTEM}, {"role": "user", "content": prompt}]);
    let options = json!({"num_ctx": 4096});
    let body = json!({"model": name, "stream": false, "keep_alive": "1m", "options": options, "messages": messages});
    let reply = reqwest::Client::new().post(ollama("/api/chat")).json(&body).timeout(LIMIT).send().await?;
    let reply: Value = reply.json().await?;
    let Some(answer) = reply["message"]["content"].as_str() else {
        bail!("Ollama: {}", reply["error"].as_str().unwrap_or("no answer"));
    };
    // What it thought before answering is not the answer.
    Ok(answer.rsplit("</think>").next().unwrap_or_default().trim().into())
}

/// A model larger than the free memory would make the computer swap.
async fn fits(name: &str) -> Result<()> {
    let list = async |path: &str| -> Result<Vec<Value>> {
        let reply = reqwest::Client::new().get(ollama(path)).timeout(Duration::from_secs(5)).send().await;
        let reply: Value = reply.context("Ollama is not running")?.json().await?;
        Ok(reply["models"].as_array().cloned().unwrap_or_default())
    };
    let is_it = |m: &&Value| m["name"].as_str().is_some_and(|n| n == name || n.strip_suffix(":latest") == Some(name));
    let installed = list("/api/tags").await?;
    let found = installed.iter().find(is_it).with_context(|| format!("not installed: ollama pull {name}"))?;
    if list("/api/ps").await?.iter().any(|m| is_it(&m)) {
        return Ok(());
    }
    let memory = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let free =
        memory.lines().find_map(|l| l.strip_prefix("MemAvailable:")?.trim().strip_suffix(" kB")?.parse::<f64>().ok());
    let free = free.unwrap_or(f64::MAX) * 1024.0;
    // The weights, some 0.6 GB of context, and 1 GB for everything else.
    let need = found["size"].as_f64().unwrap_or(0.0) + 1.6e9;
    ensure!(
        free >= need,
        "needs {:.1} GB free and there are {:.1}: close some programs or use a smaller model",
        need / 1e9,
        free / 1e9
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_options() {
        let read = |args: &[&str]| Options::read(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        let o = read(&["--models", "sonnet, ollama:qwen3:4b", "--reps", "2"]).unwrap();
        assert_eq!((o.models[1].as_str(), o.reps, o.tasks.len()), ("ollama:qwen3:4b", 2, 0));
        assert_eq!(read(&[]).unwrap().reps, 5);
        assert!(read(&["--reps", "50"]).is_err() && read(&["--reps"]).is_err() && read(&["--x", "1"]).is_err());
    }
}
