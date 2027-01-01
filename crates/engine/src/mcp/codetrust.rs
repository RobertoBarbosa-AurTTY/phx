//! Lets an agent ask whether what it changed is verified. It runs the types and the tests of the project, so it asks for
//! permission as a command does. `CTUI_PROJECT_DIR` is its folder.
use super::required;
use crate::settings::Settings;
use anyhow::{Context, anyhow, bail};
use phx_base::env;
use phx_domain::session::Input;
use phx_trust::{Asked, By, Verdict};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::sync::watch;

const CHECK: &str = "codetrust_check";
/// After this many that did not pass in a row, only the user decides.
const MOST: u32 = 3;
/// Of this conversation: each one has its own server.
static FAILED: AtomicU32 = AtomicU32::new(0);

pub fn tools() -> Value {
    json!([{
        "name": CHECK,
        "description": "Verifies everything that is different from the last commit, with the project's own tools: checks the types and runs the tests. Call it once when you finish changing code, before you say that it is done; it may take minutes. The verdict comes from what ran, not from your summary. Correct what it confirms and call it again. The commands run apart from the rest of the computer, usually without network: only the user changes that, with /isolation. Never weaken a test or a setting to pass, and tell the user what was not verified.",
        "inputSchema": {"type": "object", "required": ["summary"], "properties": {
            "summary": {"type": "string", "description": "what you changed and what you believe works, in one or two sentences: it is shown to the user beside what was seen"}
        }},
    }])
}

pub async fn call(tool: &str, args: &Input) -> anyhow::Result<String> {
    if tool != CHECK {
        bail!("unknown tool: {tool}");
    }
    let said = required(args, "summary")?.to_string();
    let cwd = env::var("CTUI_PROJECT_DIR").map(PathBuf::from).or_else(|| std::env::current_dir().ok());
    let cwd = cwd.context("the project's folder is gone")?;
    let (_going, stop) = watch::channel(false);
    let asked = Asked { by: By::Agent, request: String::new(), said };
    let check =
        phx_trust::check(&cwd, asked, Settings::load().isolation, stop, |_| {}).await.map_err(|e| anyhow!(e))?;
    Ok(phx_trust::report(&check) + &enough(&FAILED, check.verdict))
}

/// Ends the circle of correcting and checking.
fn enough(failed: &AtomicU32, verdict: Verdict) -> String {
    if matches!(verdict, Verdict::Approved | Verdict::ApprovedWithWarnings) {
        failed.store(0, Ordering::Relaxed);
        return String::new();
    }
    let times = failed.fetch_add(1, Ordering::Relaxed) + 1;
    if times < MOST {
        return String::new();
    }
    format!(
        "\n\nIt did not pass {times} times in a row. Stop here: do not correct or check again, tell the user what is left and ask what to do."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correcting_does_not_go_on_forever() {
        let failed = AtomicU32::new(0);
        assert_eq!(enough(&failed, Verdict::Rejected), "");
        assert_eq!(enough(&failed, Verdict::Approved), "");
        for _ in 0..2 {
            assert_eq!(enough(&failed, Verdict::Incomplete), "");
        }
        assert!(enough(&failed, Verdict::Rejected).contains("3 times in a row. Stop here"));
    }

    #[tokio::test]
    async fn says_what_is_missing() {
        assert_eq!(call(CHECK, &Input::new()).await.unwrap_err().to_string(), "summary is required");
        assert_eq!(call("nope", &Input::new()).await.unwrap_err().to_string(), "unknown tool: nope");
    }
}
