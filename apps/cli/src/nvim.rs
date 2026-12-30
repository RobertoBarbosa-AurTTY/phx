//! Neovim in the terminal of phx (`/nvim`), which is handed over meanwhile. Focus mode covers it too.
use anyhow::{Context, Result};
use phx_base::shell;
use std::path::Path;
use std::time::Duration;
use tokio::process::{Child, Command};

pub struct Nvim {
    pub child: Child,
    /// Its socket, the curtain and the answer; gone with it.
    dir: tempfile::TempDir,
    /// The reason it is showing.
    shown: Option<String>,
}

impl Nvim {
    /// `file` opens with the last answer beside it.
    pub fn start(cwd: &Path, file: &str, answer: Option<&str>) -> Result<Self> {
        let dir = tempfile::Builder::new().prefix("phx-nvim-").tempdir()?;
        let curtain = dir.path().join("curtain.lua");
        std::fs::write(&curtain, include_str!("nvim.lua"))?;
        let mut command = Command::new("nvim");
        command.current_dir(cwd).arg("--listen").arg(dir.path().join("sock"));
        command.arg("-c").arg(format!("lua dofile([==[{}]==])", curtain.display()));
        match (file, answer) {
            ("", _) => {}
            (file, None) => drop(command.args(["--", file])),
            (file, Some(answer)) => {
                let beside = dir.path().join("answer.md");
                std::fs::write(&beside, answer)?;
                command.args(["-O", "--", file]).arg(beside);
            }
        }
        let child = command.spawn().context("could not open nvim")?;
        Ok(Self { child, dir, shown: None })
    }

    /// Covers it, or uncovers it. Called at every check, so one that did not work is tried again.
    pub async fn lock(&mut self, reason: Option<&str>) {
        if self.shown.as_deref() == reason {
            return;
        }
        let call = match reason {
            Some(why) => format!("v:lua.phx_lock('{}')", why.replace('\'', "''")),
            None => "v:lua.phx_unlock()".into(),
        };
        let socket = self.dir.path().join("sock");
        let args = ["--server", &socket.to_string_lossy(), "--remote-expr", &call];
        if shell::output("nvim", &args, None, Duration::from_secs(2)).await.is_some() {
            self.shown = reason.map(Into::into);
        }
    }
}
