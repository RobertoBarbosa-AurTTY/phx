//! "Where we stopped", kept by the model, and the past conversations of the project. `CTUI_PROJECT_DIR` is its folder.
use super::{required, text};
use anyhow::{Context, bail};
use phx_base::env;
use phx_domain::memory::{Memory, State};
use phx_domain::session::Input;
use serde_json::{Value, json};
use std::path::PathBuf;

pub fn tools() -> Value {
    let string = |description: &str| json!({"type": "string", "description": description});
    json!([
        {
            "name": "memory_save",
            "description": "Saves where the work on this project stopped. It replaces the previous state, so send everything still true.",
            "inputSchema": {"type": "object", "required": ["goal", "done", "pending"], "properties": {
                "goal": string("what the user is trying to achieve"),
                "done": string("what is finished"),
                "pending": string("what is left, and the next step"),
                "decisions": string("decisions taken and why"),
            }},
        },
        {
            "name": "memory_read",
            "description": "Without arguments: the saved state and the list of past conversations. With `session` (a name from that list): that conversation.",
            "inputSchema": {"type": "object", "properties": {"session": string("name of a past conversation")}},
        },
    ])
}

pub fn call(tool: &str, args: &Input) -> anyhow::Result<String> {
    let cwd = env::var("CTUI_PROJECT_DIR").map(PathBuf::from).or_else(|| std::env::current_dir().ok());
    call_in(&Memory::of(&cwd.context("the project's folder is gone")?), tool, args)
}

fn call_in(memory: &Memory, tool: &str, args: &Input) -> anyhow::Result<String> {
    match tool {
        "memory_save" => {
            let decisions = Some(text(args, "decisions")).filter(|d| !d.is_empty());
            let state = State {
                goal: required(args, "goal")?,
                done: text(args, "done"),
                pending: text(args, "pending"),
                decisions,
            };
            memory.save_state(&state)?;
            Ok("state saved".into())
        }
        "memory_read" => match text(args, "session") {
            "" => {
                let list: Vec<String> =
                    memory.sessions().iter().rev().map(|n| format!("- {n}: {}", memory.title(n))).collect();
                let or = |s: String, none: &str| if s.is_empty() { none.to_string() } else { s };
                Ok([or(memory.state(), "no saved state"), or(list.join("\n"), "no past conversations")].join("\n\n"))
            }
            name => memory.session(name).with_context(|| format!("no conversation named {name}")),
        },
        other => bail!("unknown tool: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let memory = Memory::at(dir.path(), std::path::Path::new("/w/shop"));
        let call = |tool: &str, args: Value| {
            call_in(&memory, tool, args.as_object().unwrap()).unwrap_or_else(|e| format!("error: {e}"))
        };
        assert_eq!(call("memory_read", json!({})), "no saved state\n\nno past conversations");
        assert_eq!(call("memory_save", json!({"goal": " "})), "error: goal is required");
        assert_eq!(call("memory_save", json!({"goal": "ship it", "done": "half", "pending": "rest"})), "state saved");
        assert!(call("memory_read", json!({})).contains("ship it"));
        assert_eq!(
            call("memory_read", json!({"session": "../../etc/passwd"})),
            "error: no conversation named ../../etc/passwd"
        );
    }
}
