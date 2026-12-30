//! Focus mode in the terminal (`--focus --tui`): the window is that of the terminal, which says its id in `WINDOWID`.
use anyhow::{Context, Result, ensure};
use phx_base::bspwm::{bspc, lock_reason, read_desk};
use std::process::{Command, Stdio};

#[derive(Clone, Copy)]
pub struct Window(u32);

/// Puts the window back as it was.
pub struct Fullscreen(u32);

impl Drop for Fullscreen {
    fn drop(&mut self) {
        // The window may be gone already.
        let _ = Command::new("bspc").args(["node", &self.0.to_string(), "-t", "tiled"]).stderr(Stdio::null()).status();
    }
}

impl Window {
    pub async fn enter() -> Result<(Self, Option<Fullscreen>)> {
        let own = std::env::var("WINDOWID").ok().and_then(|id| id.parse().ok());
        let own: u32 = own.context("focus mode: the terminal did not set WINDOWID")?;
        let desk = read_desk(Some(own)).await.context("focus mode needs bspwm")?;
        ensure!(desk.windows.contains(&own), "focus mode: bspwm does not manage this window");
        if desk.fullscreen {
            return Ok((Self(own), None));
        }
        bspc(&["node", &own.to_string(), "-t", "fullscreen"]).await.context("focus mode needs bspwm")?;
        Ok((Self(own), Some(Fullscreen(own))))
    }

    /// Why phx cannot be used now.
    pub async fn lock(self) -> Option<String> {
        lock_reason(Some(self.0), read_desk(Some(self.0)).await.as_ref())
    }
}
