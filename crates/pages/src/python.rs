//! The optional parts written in Python: the Knowledge Engine and the voice, each with an environment of its own.
use phx_base::{paths, shell};
use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[derive(Clone, Copy, Debug)]
pub enum Part {
    Knowledge,
    Voice,
}

impl Part {
    pub fn python(self) -> PathBuf {
        let name = match self {
            Self::Knowledge => "knowledge-venv",
            Self::Voice => "voice-venv",
        };
        paths::data().join(name).join("bin/python")
    }

    pub fn installed(self) -> bool {
        self.python().exists()
    }

    /// One of phx's own scripts, carried in the program.
    pub fn script(self, source: &str) -> Command {
        let mut command = shell::command(self.python());
        command.args(["-I", "-c", source]);
        command
    }
}

/// What it prints; its error is the last thing it said.
pub async fn output(mut command: Command, limit: Duration) -> io::Result<Vec<u8>> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let out =
        tokio::time::timeout(limit, command.output()).await.map_err(|_| io::Error::other("it took too long"))??;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(io::Error::other(phx_base::text::tail(said.trim(), 1000).to_string()))
}
