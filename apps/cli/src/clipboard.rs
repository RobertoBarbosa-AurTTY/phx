//! The clipboard of the desktop, through the programs it has: wl-clipboard or xclip.
use crate::images::Attachment;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use phx_base::shell;
use std::io::Write;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const LIMIT: Duration = Duration::from_secs(5);
const PICTURES: [&str; 5] = ["image/png", "image/jpeg", "image/webp", "image/gif", "image/bmp"];
const TEXTS: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "TEXT", "STRING"];

type Tool = (&'static str, &'static [&'static str]);

/// Those of this session first.
fn in_order(wayland: Tool, x11: Tool) -> [Tool; 2] {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() { [wayland, x11] } else { [x11, wayland] }
}

pub async fn copy(text: String) {
    for (program, args) in in_order(("wl-copy", &[]), ("xclip", &["-selection", "clipboard"])) {
        let mut command = shell::command(program);
        command.args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
        // It stays, to give the text to who pastes it.
        command.kill_on_drop(false);
        let Ok(mut child) = command.spawn() else { continue };
        if let Some(mut input) = child.stdin.take()
            && input.write_all(text.as_bytes()).await.is_ok()
        {
            return;
        }
    }
    // Without them, the terminal itself may do it (OSC 52), even through ssh.
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{}\x07", STANDARD.encode(text)).and_then(|()| out.flush());
}

/// What the clipboard has, in the first of `kinds` it offers.
async fn read(kinds: &[&str]) -> Option<Vec<u8>> {
    let lists: [Tool; 2] =
        in_order(("wl-paste", &["--list-types"]), ("xclip", &["-selection", "clipboard", "-t", "TARGETS", "-o"]));
    for (program, args) in lists {
        let Some(offered) = shell::output(program, args, None, LIMIT).await else { continue };
        let Some(kind) = kinds.iter().find(|k| offered.lines().any(|l| l.trim() == **k)) else { continue };
        let mut command = shell::command(program);
        match program {
            "xclip" => command.args(["-selection", "clipboard", "-t", kind, "-o"]),
            _ => command.args(["--no-newline", "--type", kind]),
        };
        command.stdin(Stdio::null());
        if let Ok(Ok(out)) = tokio::time::timeout(LIMIT, command.output()).await
            && out.status.success()
            && !out.stdout.is_empty()
        {
            return Some(out.stdout);
        }
    }
    None
}

pub async fn picture() -> Option<Attachment> {
    let bytes = read(&PICTURES).await?;
    tokio::task::spawn_blocking(|| Attachment::new(bytes).ok()).await.ok()?
}

pub async fn text() -> Option<String> {
    Some(String::from_utf8_lossy(&read(&TEXTS).await?).into_owned())
}
