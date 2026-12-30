//! Focus mode (bspwm only): phx is usable only while it is the one window of the desktop, in fullscreen.
use crate::shell;
use std::time::Duration;

/// How often the desktop is looked at.
pub const EVERY: Duration = Duration::from_millis(500);

pub struct Desk {
    pub windows: Vec<u32>,
    pub fullscreen: bool,
}

/// Why phx cannot be used now.
pub fn lock_reason(own: Option<u32>, desk: Option<&Desk>) -> Option<String> {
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
pub async fn bspc(args: &[&str]) -> Option<Vec<u32>> {
    let mut command = shell::command("bspc");
    let out = tokio::time::timeout(Duration::from_secs(2), command.args(args).output()).await.ok()?.ok()?;
    if !matches!(out.status.code(), Some(0 | 1)) {
        return None;
    }
    let id = |line: &str| u32::from_str_radix(line.trim().trim_start_matches("0x"), 16).ok();
    Some(String::from_utf8_lossy(&out.stdout).lines().filter_map(id).collect())
}

pub async fn read_desk(own: Option<u32>) -> Option<Desk> {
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
