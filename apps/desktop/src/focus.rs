//! Focus mode (`--focus`, bspwm only): phx is usable only while it is the one window of the desktop, in fullscreen.
//! Otherwise the page is covered. Only closing the window ends it.
use phx_base::shell;
use std::time::Duration;
use tauri::WebviewWindow;

const EVERY: Duration = Duration::from_millis(500);

struct Desk {
    windows: Vec<u32>,
    fullscreen: bool,
}

fn lock_reason(own: Option<u32>, desk: Option<&Desk>) -> Option<String> {
    let Some(desk) = desk else { return Some("não consegui falar com o bspwm".into()) };
    if own.is_none_or(|own| !desk.windows.contains(&own)) {
        return Some("não achei a janela do phx".into());
    }
    match desk.windows.len() - 1 {
        0 if desk.fullscreen => None,
        0 => Some("volte o phx para a tela cheia".into()),
        1 => Some("feche a outra janela".into()),
        others => Some(format!("feche as outras {others} janelas")),
    }
}

/// Nodes that match; code 1 means none does, and any other failure that bspwm did not answer.
async fn bspc(args: &[&str]) -> Option<Vec<u32>> {
    let mut command = shell::command("bspc");
    let out = tokio::time::timeout(Duration::from_secs(2), command.args(args).output()).await.ok()?.ok()?;
    if !matches!(out.status.code(), Some(0 | 1)) {
        return None;
    }
    let id = |line: &str| u32::from_str_radix(line.trim().trim_start_matches("0x"), 16).ok();
    Some(String::from_utf8_lossy(&out.stdout).lines().filter_map(id).collect())
}

async fn read_desk(own: Option<u32>) -> Option<Desk> {
    let windows = bspc(&["query", "-N", "-n", ".window"]).await?;
    let full = match own {
        Some(own) => {
            let node = format!("{own}.window.fullscreen");
            bspc(&["query", "-N", "-n", &node]).await?
        }
        None => vec![],
    };
    Some(Desk { windows, fullscreen: !full.is_empty() })
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocks_only_alone_and_in_fullscreen() {
        let reason = |windows: &[u32], fullscreen| {
            lock_reason(Some(1), Some(&Desk { windows: windows.into(), fullscreen })).unwrap_or_default()
        };
        assert_eq!(reason(&[1], true), "");
        assert_eq!(reason(&[1], false), "volte o phx para a tela cheia");
        assert_eq!(reason(&[1, 2], true), "feche a outra janela");
        assert_eq!(reason(&[1, 2, 3], true), "feche as outras 2 janelas");
        assert_eq!(reason(&[2], true), "não achei a janela do phx");
        assert!(lock_reason(Some(1), None).is_some());
    }
}
