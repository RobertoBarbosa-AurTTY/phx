//! The voice of the chat: one Python process that hears (Whisper) and speaks, kept while in use, because the models take
//! seconds to load, and closed after a while to give their memory back.
use crate::python::Part;
use crate::{Problem, because};
use phx_base::shell;
use serde::Deserialize;
use serde_json::{Value, json};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::Mutex;

const SCRIPT: &str = include_str!("../../../python/voice.py");
const IDLE: Duration = Duration::from_secs(600);
/// Longer than any answer it gives.
const LIMIT: Duration = Duration::from_secs(120);
/// A minute of speech is under 3 MB in base64.
const MAX_AUDIO: usize = 6_000_000;
const MAX_TEXT: usize = 2000;

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Ask {
    /// Loads the models ahead of the first word.
    Warm,
    Stt {
        audio: String,
    },
    Tts {
        text: String,
    },
}

struct Worker {
    _child: Child,
    to: ChildStdin,
    from: Lines<BufReader<ChildStdout>>,
    uses: u64,
}

/// One request at a time, which is also how the process answers them.
static WORKER: Mutex<Option<Worker>> = Mutex::const_new(None);

fn start() -> Result<Worker, Problem> {
    if !Part::Voice.installed() {
        return Err("A voz não está instalada: rode `phx setup voice` no terminal.".into());
    }
    let mut command = shell::command(Part::Voice.python());
    command.args(["-I", "-c", SCRIPT]);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).kill_on_drop(true);
    let failed = "Não consegui iniciar a voz.";
    let mut child = command.spawn().map_err(because(failed))?;
    let (Some(to), Some(from)) = (child.stdin.take(), child.stdout.take()) else { return Err(failed.into()) };
    Ok(Worker { _child: child, to, from: BufReader::new(from).lines(), uses: 0 })
}

impl Worker {
    async fn ask(&mut self, ask: &Value) -> std::io::Result<Value> {
        self.to.write_all(format!("{ask}\n").as_bytes()).await?;
        self.to.flush().await?;
        let line = self.from.next_line().await?.ok_or_else(|| std::io::Error::other("it stopped"))?;
        Ok(serde_json::from_str(&line)?)
    }
}

/// `{text}` of what was heard, `{audio}` of what was said, or nothing.
pub async fn ask(ask: Ask) -> Result<Value, Problem> {
    let request = match ask {
        Ask::Warm => json!({"id": 1, "op": "warm"}),
        Ask::Stt { audio } if audio.len() > MAX_AUDIO => return Err("Fala longa demais.".into()),
        Ask::Stt { audio } => json!({"id": 1, "op": "stt", "audio": audio}),
        Ask::Tts { text } => json!({"id": 1, "op": "tts", "text": text.chars().take(MAX_TEXT).collect::<String>()}),
    };
    let mut slot = WORKER.lock().await;
    // Taken out while it works: one that fails halfway is not used again, for its answers would be out of step.
    let mut worker = match slot.take() {
        Some(worker) => worker,
        None => start()?,
    };
    let stopped = "O processo de voz parou.";
    let answer = tokio::time::timeout(LIMIT, worker.ask(&request)).await.map_err(because(stopped))?;
    let answer = answer.map_err(because(stopped))?;
    worker.uses += 1;
    let uses = worker.uses;
    *slot = Some(worker);
    drop(slot);
    tokio::spawn(async move {
        tokio::time::sleep(IDLE).await;
        let mut slot = WORKER.lock().await;
        if slot.as_ref().is_some_and(|w| w.uses == uses) {
            *slot = None;
        }
    });
    match answer["error"].as_str() {
        Some(error) => Err(error.into()),
        None => Ok(answer),
    }
}
