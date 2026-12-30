use super::text;
use anyhow::{bail, ensure};
use phx_domain::redact::redact;
use phx_domain::session::Input;
use phx_models::radar::{Query, search};
use serde_json::{Value, json};

pub fn tools() -> Value {
    json!([{
        "name": "radar_search",
        "description": "Asks Grok what is new on X and the web about a topic: recent posts, releases and discussions, each with date, author and link. Use it for fresh information (new tools, releases, breaking changes, what practitioners report), not for fundamentals. Results are unverified leads: check the link or the official docs before relying on them. Slow (about a minute) and capped per day.",
        "inputSchema": {"type": "object", "required": ["topic"], "properties": {
            "topic": {"type": "string", "description": "what to look for, specific (e.g. 'MCP spec changes', 'prompt caching in agent frameworks')"},
            "days": {"type": "number", "description": "how far back, 1–30 days (default 14)"},
            "focus": {"type": "string", "description": "optional: what matters most in the answer"},
        }},
    }])
}

pub async fn call(tool: &str, args: &Input) -> anyhow::Result<String> {
    if tool != "radar_search" {
        bail!("unknown tool: {tool}");
    }
    // What leaves the computer goes through the same mask as the chat.
    let cwd = std::env::current_dir().unwrap_or_default();
    let clean = |key: &str| redact(text(args, key), &cwd, false).text;
    let days = args.get("days").and_then(Value::as_f64).unwrap_or(14.0).round().clamp(1.0, 30.0) as u32;
    let query = Query { topic: clean("topic"), days, focus: clean("focus") };
    ensure!(!query.topic.is_empty(), "topic is required");
    search(&query).await
}
