//! The logs panel: follows a container or a command, marks its errors and cuts out the part worth investigating.
use phx_base::{env, shell, text};
use regex::Regex;
use serde::Serialize;
use std::path::Path;
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::sync::{mpsc, oneshot};

const MAX_LINES: usize = 3000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warn,
    Info,
    Stack,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Grows for ever, so the front-ends know which lines they already have.
    pub id: u64,
    pub text: String,
    pub level: Level,
    /// The lines of one entry (a message and its stack trace) share it.
    entry: u64,
}

fn matches(re: &LazyLock<Regex>, text: &str) -> bool {
    re.is_match(text)
}

macro_rules! pattern {
    ($name:ident, $re:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).expect("a constant pattern"));
    };
}
pattern!(STACK, r"^\s+at\s|^\s+\.\.\. \d+ more|^\s*Caused by:");
pattern!(JSON_LEVEL, r#""level"\s*:\s*"?(\w+)"#);
pattern!(
    ERROR,
    r"(?i)\b(error|err!|fatal|exception|panic|unhandled|traceback|ECONNREFUSED|ETIMEDOUT|EADDRINUSE)(\b|$|\s)"
);
pattern!(WARN, r"(?i)\b(warn|warning|deprecated)\b");

fn level_of(text: &str, before: Option<Level>) -> Level {
    if matches(&STACK, text) {
        return if matches!(before, Some(Level::Error | Level::Stack)) { Level::Stack } else { Level::Info };
    }
    if let Some(m) = JSON_LEVEL.captures(text) {
        // pino: 50 is an error, 40 a warning.
        let name = m[1].to_lowercase();
        let number = name.parse::<u32>().unwrap_or(0);
        return match () {
            _ if number >= 50 || name.contains("error") || name.contains("fatal") => Level::Error,
            _ if number >= 40 || name.contains("warn") => Level::Warn,
            _ => Level::Info,
        };
    }
    match () {
        _ if matches(&ERROR, text) => Level::Error,
        _ if matches(&WARN, text) => Level::Warn,
        _ => Level::Info,
    }
}

/// What a log being followed says.
#[derive(Debug, PartialEq)]
pub enum LogEvent {
    Line(String),
    Ended(Option<i32>),
}

#[derive(Debug)]
pub struct Logs {
    /// The container or the command.
    pub spec: String,
    /// Opened by `/test`: with a score and a button to fix.
    pub tests: bool,
    pub live: bool,
    pub lines: Vec<Line>,
    first_id: u64,
    last_id: u64,
    entries: u64,
    /// Dropped to end the program.
    _stop: Option<oneshot::Sender<()>>,
}

impl Logs {
    /// Starts following; what it says comes in the channel and must be given to [`Logs::take`].
    /// `from`: the last id used by the log before this one.
    pub fn follow(spec: &str, container: bool, tests: bool, cwd: &Path, from: u64) -> (Self, mpsc::Receiver<LogEvent>) {
        let mut command = shell::command(if container { "docker" } else { "sh" });
        if container {
            command.args(["logs", "-f", "--tail", "300", "--", spec]);
        } else {
            command.args(["-c", spec]).envs(env::secrets());
        }
        command.current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // With a limit: a program that shouts waits for phx instead of filling the memory.
        let (tx, events) = mpsc::channel(1000);
        let (stop, mut stopped) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let mut child = match command.spawn() {
                Ok(child) => child,
                Err(e) => {
                    let _ = tx.send(LogEvent::Line(format!("[logs] {e}"))).await;
                    let _ = tx.send(LogEvent::Ended(None)).await;
                    return;
                }
            };
            let pid = child.id();
            let (out, err) = (child.stdout.take(), child.stderr.take());
            let reading = async {
                tokio::join!(pass(out, &tx), pass(err, &tx));
                child.wait().await.ok().and_then(|s| s.code())
            };
            tokio::select! {
                code = reading => drop(tx.send(LogEvent::Ended(code)).await),
                _ = &mut stopped => {
                    if let Some(pid) = pid {
                        shell::kill_group(pid, "-TERM").await;
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        shell::kill_group(pid, "-KILL").await;
                    }
                }
            }
        });
        let logs = Self {
            spec: spec.into(),
            tests,
            live: true,
            lines: vec![],
            first_id: from,
            last_id: from,
            entries: 0,
            _stop: Some(stop),
        };
        (logs, events)
    }

    pub fn take(&mut self, event: LogEvent) {
        match event {
            LogEvent::Line(raw) => {
                let text = text::sanitize(raw.trim_end_matches('\r'));
                let before = self.lines.last();
                let level = level_of(&text, before.map(|l| l.level));
                let joins = level == Level::Stack || (text.starts_with(char::is_whitespace) && !text.trim().is_empty());
                match before.filter(|_| joins) {
                    Some(l) => self.push(text, level, l.entry),
                    None => self.push_entry(text, level),
                }
            }
            LogEvent::Ended(code) => {
                self.live = false;
                let code = code.map_or("?".into(), |c| c.to_string());
                self.push_entry(format!("[logs] exited (code {code})"), Level::Info);
            }
        }
    }

    fn push_entry(&mut self, text: String, level: Level) {
        self.entries += 1;
        self.push(text, level, self.entries);
    }

    fn push(&mut self, text: String, level: Level, entry: u64) {
        self.last_id += 1;
        self.lines.push(Line { id: self.last_id, text, level, entry });
        // In bulk: taking one off the front at each line would be slow.
        if self.lines.len() > MAX_LINES + 500 {
            self.lines.drain(..500);
        }
    }

    /// Tells it from the others.
    pub fn serial(&self) -> u64 {
        self.first_id
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    /// The first line a front-end may still show.
    pub fn next_id(&self) -> u64 {
        self.last_id + 1
    }

    pub fn last_error(&self) -> Option<usize> {
        self.lines.iter().rposition(|l| l.level == Level::Error)
    }

    /// The entry of a line; for one that stands alone, the lines around it.
    pub fn excerpt(&self, index: usize) -> String {
        let Some(line) = self.lines.get(index) else { return String::new() };
        let same = |l: &&Line| l.entry == line.entry;
        let start = index - self.lines[..index].iter().rev().take_while(same).count();
        let end = index + self.lines[index..].iter().take_while(same).count();
        let range = if end - start > 1 { start..end } else { index.saturating_sub(3)..end };
        self.lines[range].iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
    }
}

async fn pass(from: Option<impl AsyncRead + Unpin>, to: &mpsc::Sender<LogEvent>) {
    let Some(from) = from else { return };
    let mut reader = BufReader::new(from);
    let mut line = vec![];
    while let Ok(1..) = reader.read_until(b'\n', &mut line).await {
        let text = String::from_utf8_lossy(&line).trim_end_matches('\n').to_string();
        line.clear();
        if to.send(LogEvent::Line(text)).await.is_err() {
            return;
        }
    }
}

/// The containers running now; none without docker.
pub async fn containers() -> Vec<String> {
    let out = shell::output("docker", &["ps", "--format", "{{.Names}}"], None, Duration::from_secs(5)).await;
    out.unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).map(Into::into).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(lines: &[&str]) -> Logs {
        let mut logs = Logs {
            spec: "x".into(),
            tests: false,
            live: true,
            lines: vec![],
            first_id: 0,
            last_id: 0,
            entries: 0,
            _stop: None,
        };
        lines.iter().for_each(|l| logs.take(LogEvent::Line(l.to_string())));
        logs
    }

    #[test]
    fn levels() {
        let levels: Vec<Level> = of(&[
            "started",
            "TypeError: x is an Error",
            "    at f (a.ts:1)",
            "ok",
            "    at odd",
            "WARN slow",
            r#"{"level":50,"msg":"a"}"#,
            r#"{"level":"warn"}"#,
            r#"{"level":30,"msg":"error"}"#,
        ])
        .lines
        .iter()
        .map(|l| l.level)
        .collect();
        use Level::*;
        assert_eq!(levels, [Info, Error, Stack, Info, Info, Warn, Error, Warn, Info]);
    }

    #[test]
    fn the_excerpt_is_the_entry_or_what_is_around() {
        let logs = of(&["a", "b", "c", "d", "Error: x", "    at f", "    at g", "e", "Error: alone", "z"]);
        assert_eq!(logs.excerpt(5), "Error: x\n    at f\n    at g");
        assert_eq!(logs.last_error(), Some(8));
        assert_eq!(logs.excerpt(8), "    at f\n    at g\ne\nError: alone");
        assert_eq!(logs.excerpt(99), "");
    }

    #[test]
    fn old_lines_go_and_the_ids_do_not_come_back() {
        let mut logs = of(&vec!["x"; MAX_LINES + 501]);
        assert_eq!((logs.lines.len(), logs.lines[0].id), (MAX_LINES + 1, 501));
        logs.clear();
        logs.take(LogEvent::Line("y".into()));
        assert_eq!(logs.lines[0].id, MAX_LINES as u64 + 502);
    }

    #[tokio::test]
    async fn follows_a_command_and_ends_it() {
        let (mut logs, mut events) = Logs::follow("echo a; echo b >&2; exit 3", false, true, Path::new("/"), 0);
        while let Some(event) = events.recv().await {
            logs.take(event);
        }
        let last = logs.lines.last().unwrap();
        assert!(!logs.live && logs.lines.len() == 3 && last.text == "[logs] exited (code 3)");
        let (logs, mut events) = Logs::follow("echo a; sleep 30", false, false, Path::new("/"), 0);
        assert_eq!(events.recv().await, Some(LogEvent::Line("a".into())));
        drop(logs);
        assert_eq!(tokio::time::timeout(Duration::from_secs(5), events.recv()).await.unwrap(), None);
    }
}
