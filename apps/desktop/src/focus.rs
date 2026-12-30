//! Focus mode (`--focus`, bspwm only): the page is covered while phx may not be used. Only closing the window ends it.
use phx_base::bspwm::{EVERY, bspc, lock_reason, read_desk};
use phx_base::shell;
use std::time::Duration;
use tauri::WebviewWindow;

/// The id bspwm knows the window by.
async fn own_window() -> Option<u32> {
    let pid = std::process::id().to_string();
    let args = ["search", "--pid", &pid, "--name", "^Phoenix$"];
    let out = shell::output("xdotool", &args, None, Duration::from_secs(2)).await?;
    out.lines().last()?.trim().parse().ok()
}

pub fn start(window: WebviewWindow) {
    let _ = window.set_fullscreen(true);
    tauri::async_runtime::spawn(async move {
        let mut own = None;
        loop {
            if own.is_none() {
                own = own_window().await;
            }
            let mut desk = read_desk(own).await;
            // Alone but out of fullscreen (a video leaving its own does that): put it back.
            if let (Some(own), Some(d)) = (own, &desk)
                && d.windows == [own]
                && !d.fullscreen
            {
                bspc(&["node", &own.to_string(), "-t", "fullscreen"]).await;
                desk = read_desk(Some(own)).await;
            }
            let reason = lock_reason(own, desk.as_ref());
            let reason = serde_json::Value::from(reason.unwrap_or_default());
            // Every time, so that a page that reloaded is covered again.
            if window.eval(format!("({CURTAIN})({reason})")).is_err() {
                return;
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

/// A modal dialog sits above everything and leaves what is under it inert.
const CURTAIN: &str = include_str!("curtain.js");
