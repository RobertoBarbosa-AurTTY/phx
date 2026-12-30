//! A program that talks in JSON lines (Claude Code, Grok): written to without ever blocking its reader, and ended with
//! everything it started.
use crate::{shell, text};
use serde_json::Value;
use std::io;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

const STDERR_KEPT: usize = 4000;
/// How long a program has to end by itself.
const GRACE: Duration = Duration::from_millis(1500);

pub struct Talk {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    /// Dropped to close its stdin.
    input: Option<mpsc::UnboundedSender<String>>,
    errors: Arc<Mutex<String>>,
    reader: JoinHandle<()>,
}

/// How it ended: its code (none: killed) and the end of what it wrote to stderr.
pub struct Ended {
    pub code: Option<i32>,
    pub stderr: String,
}

impl Talk {
    /// `command` comes from [`shell::command`].
    pub fn start(mut command: Command) -> io::Result<Self> {
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let missing = || io::Error::other("no pipe to the program");
        let mut stdin = child.stdin.take().ok_or_else(missing)?;
        let stdout = child.stdout.take().ok_or_else(missing)?;
        let mut stderr = child.stderr.take().ok_or_else(missing)?;
        let (input, mut waiting) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(line) = waiting.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                    break; // it ended: `next` says so
                }
            }
        });
        let errors = Arc::new(Mutex::new(String::new()));
        let kept = errors.clone();
        let reader = tokio::spawn(async move {
            let mut buffer = [0u8; 4096];
            while let Ok(n @ 1..) = stderr.read(&mut buffer).await {
                let mut all = kept.lock().unwrap_or_else(|e| e.into_inner());
                all.push_str(&String::from_utf8_lossy(&buffer[..n]));
                let end = text::tail(&all, STDERR_KEPT).to_string();
                *all = end;
            }
        });
        Ok(Self { child, lines: BufReader::new(stdout).lines(), input: Some(input), errors, reader })
    }

    pub fn write(&self, message: &Value) {
        if let Some(input) = &self.input {
            let _ = input.send(format!("{message}\n"));
        }
    }

    /// The next message; `None` when it closed its output. Lines that are not JSON are noise. Safe inside `select!`.
    pub async fn next(&mut self) -> Option<Value> {
        while let Ok(Some(line)) = self.lines.next_line().await {
            if let Ok(message) = serde_json::from_str(&line) {
                return Some(message);
            }
        }
        None
    }

    /// Waits for the end of a program that closed its output.
    pub async fn ended(mut self) -> Ended {
        self.input = None;
        let code = match tokio::time::timeout(GRACE, self.child.wait()).await {
            Ok(status) => status.ok().and_then(|s| s.code()),
            Err(_) => return self.stop().await,
        };
        // What it started may still hold stderr open: do not wait for it for long.
        let _ = tokio::time::timeout(Duration::from_millis(200), &mut self.reader).await;
        self.end(code)
    }

    /// Asks it to end, then makes it, with all it started.
    pub async fn stop(mut self) -> Ended {
        self.input = None;
        let Some(pid) = self.child.id() else { return self.end(None) };
        shell::kill_group(pid, "-TERM").await;
        if tokio::time::timeout(GRACE, self.child.wait()).await.is_err() {
            shell::kill_group(pid, "-KILL").await;
            let _ = self.child.wait().await;
        }
        self.end(None)
    }

    fn end(self, code: Option<i32>) -> Ended {
        self.reader.abort();
        let stderr = self.errors.lock().unwrap_or_else(|e| e.into_inner()).trim().to_string();
        Ended { code, stderr }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sh(script: &str) -> Talk {
        let mut cmd = shell::command("sh");
        cmd.arg("-c").arg(script);
        Talk::start(cmd).unwrap()
    }

    #[tokio::test]
    async fn speaks_in_lines_and_skips_noise() {
        let mut talk = sh("echo noise; read line; echo \"$line\"; echo bad >&2; exit 3");
        talk.write(&json!({"a": 1}));
        assert_eq!(talk.next().await, Some(json!({"a": 1})));
        assert_eq!(talk.next().await, None);
        let end = talk.ended().await;
        assert_eq!((end.code, end.stderr.as_str()), (Some(3), "bad"));
    }

    #[tokio::test]
    async fn one_that_ignores_the_request_is_ended() {
        let mut talk = sh("trap '' TERM; echo 1; sleep 30 & wait; sleep 30");
        talk.next().await;
        let started = std::time::Instant::now();
        talk.stop().await;
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
