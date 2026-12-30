//! The model records demands as tickets instead of loose notes. `CTUI_PROJECT` names the project they are of.
use super::{required, text};
use anyhow::{Context, bail};
use phx_base::env;
use phx_domain::session::Input;
use phx_domain::tickets::{self, Change, Status, Ticket};
use serde_json::{Value, json};
use std::path::Path;

pub fn tools() -> Value {
    let string = |description: &str| json!({"type": "string", "description": description});
    json!([
        {
            "name": "ticket_open",
            "description": "Opens a demand ticket (status open) when the user asks for a concrete piece of work. Once per demand; first check ticket_list for an open one that already covers it.",
            "inputSchema": {"type": "object", "required": ["title", "scope"], "properties": {
                "title": string("short title of the demand"),
                "scope": string("what needs to be done, in one or two sentences"),
            }},
        },
        {
            "name": "ticket_status",
            "description": "Changes a ticket's status: 'done' with the solution in one sentence, 'cancelled' with the reason, or 'open' to reopen it.",
            "inputSchema": {"type": "object", "required": ["id", "status"], "properties": {
                "id": {"type": "number", "description": "ticket number"},
                "status": {"type": "string", "enum": ["open", "done", "cancelled"]},
                "result": string("solution (done) or reason (cancelled), one sentence"),
            }},
        },
        {
            "name": "ticket_list",
            "description": "Lists the current project's tickets (only open ones by default; 'history' brings done and cancelled ones).",
            "inputSchema": {"type": "object", "properties": {
                "status": {"type": "string", "enum": ["open", "done", "cancelled", "history", "all"]},
            }},
        },
    ])
}

fn line(t: &Ticket) -> String {
    let part = |mark: &str, s: &str| if s.is_empty() { String::new() } else { format!(" {mark} {s}") };
    let took = t.minutes.map(|m| format!(" ({})", tickets::duration(m))).unwrap_or_default();
    format!("#{} [{}] {}{}{}{took}", t.id, t.status.name(), t.title, part("—", &t.scope), part("→", &t.result))
}

pub async fn call(tool: &str, args: &Input) -> anyhow::Result<String> {
    let project = env::var("CTUI_PROJECT").unwrap_or_default();
    let (said, changed) = call_in(&tickets::folder(), &project, tool, args)?;
    if let Some(ticket) = changed {
        phx_sync::push_ticket(&ticket.path).await;
    }
    Ok(said)
}

/// What to say, and the ticket that changed.
fn call_in(folder: &Path, project: &str, tool: &str, args: &Input) -> anyhow::Result<(String, Option<Ticket>)> {
    match tool {
        "ticket_open" => {
            let t = tickets::open(folder, required(args, "title")?, text(args, "scope"), project)?;
            Ok((format!("ticket #{} opened: {}", t.id, t.title), Some(t)))
        }
        "ticket_status" => {
            let status = Status::parse(text(args, "status")).context("status must be open, done, cancelled")?;
            let id = args.get("id").and_then(Value::as_f64).context("id is required")? as u32;
            let result = args.get("result").and_then(Value::as_str).map(Into::into);
            let change = Change { status: Some(status), result, ..Change::default() };
            let t = tickets::update(folder, id, change)?.with_context(|| format!("ticket #{id} does not exist"))?;
            let took = t.minutes.map(|m| format!(" in {}", tickets::duration(m))).unwrap_or_default();
            Ok((format!("ticket #{} → {}{took}", t.id, t.status.name()), Some(t)))
        }
        "ticket_list" => {
            let want = Some(text(args, "status")).filter(|s| !s.is_empty()).unwrap_or("open");
            let wanted = |t: &Ticket| match want {
                "all" => true,
                "history" => t.status != Status::Open,
                other => t.status.name() == other,
            };
            let list: Vec<String> =
                tickets::list(folder, Some(project)).iter().filter(|t| wanted(t)).map(line).collect();
            let kind = if want == "all" { String::new() } else { format!("{want} ") };
            Ok((if list.is_empty() { format!("no {kind}tickets in {project}") } else { list.join("\n") }, None))
        }
        other => bail!("unknown tool: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_lists_closes_and_says_what_is_wrong() {
        let dir = tempfile::tempdir().unwrap();
        let call = |tool: &str, args: Value| {
            call_in(dir.path(), "demo", tool, args.as_object().unwrap())
                .map_or_else(|e| format!("error: {e}"), |(said, _)| said)
        };
        assert_eq!(call("ticket_open", json!({"title": "Fix it", "scope": "all of it"})), "ticket #1 opened: Fix it");
        assert_eq!(call("ticket_list", json!({})), "#1 [open] Fix it — all of it");
        assert_eq!(call("ticket_status", json!({"id": 99, "status": "done"})), "error: ticket #99 does not exist");
        assert_eq!(
            call("ticket_status", json!({"id": 1, "status": "odd"})),
            "error: status must be open, done, cancelled"
        );
        // "ticket #1 → done" is what the flows look for.
        assert!(
            call("ticket_status", json!({"id": 1, "status": "done", "result": "did"})).starts_with("ticket #1 → done")
        );
        assert_eq!(call("ticket_list", json!({})), "no open tickets in demo");
        assert!(call("ticket_list", json!({"status": "history"})).starts_with("#1 [done] Fix it — all of it → did"));
        assert_eq!(call("ticket_open", json!({"title": " "})), "error: title is required");
    }
}
