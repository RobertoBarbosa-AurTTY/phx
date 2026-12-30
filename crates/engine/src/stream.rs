//! The only place that knows the shape of `claude -p --output-format stream-json`. Claude Code publishes no schema for it,
//! so it is read defensively, and the tests pin every message phx depends on. It touches no process.
use crate::plan;
use phx_base::format;
use phx_domain::session::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Default)]
pub struct Parser {
    /// Tasks that are subagents: shells and monitors send the same messages.
    agents: HashSet<String>,
    message: String,
    /// `modelUsage` adds up over the whole process: the last totals, to get the share of each turn.
    totals: BTreeMap<String, ModelTokens>,
    streamed: HashSet<String>,
}

/// What a line produced: events, and the answer to a request phx does not know.
#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub events: Vec<SessionEvent>,
    pub reply: Option<Value>,
}

fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().into()
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// Missing, null or of another shape: the default.
fn read<T: for<'a> Deserialize<'a> + Default>(v: &Value) -> T {
    T::deserialize(v).unwrap_or_default()
}

impl Parser {
    pub fn parse(&mut self, msg: &Value) -> Parsed {
        let request = msg["type"] == "control_request";
        // What a subagent says carries its parent; how it is doing comes in the task messages, which do not.
        if msg["parent_tool_use_id"].is_string() && !request {
            return Parsed::default();
        }
        let asks = &msg["request"];
        if request && asks["subtype"] != "can_use_tool" {
            // Answered, or Claude Code would wait for ever.
            let response = json!({"subtype": "error", "request_id": msg["request_id"], "error": "unsupported"});
            return Parsed { events: vec![], reply: Some(json!({"type": "control_response", "response": response})) };
        }
        let events = match msg["type"].as_str().unwrap_or_default() {
            "system" => self.system(msg),
            "stream_event" => self.stream(&msg["event"]).into_iter().collect(),
            "assistant" => {
                let m = &msg["message"];
                let streamed = m["id"].as_str().is_some_and(|id| self.streamed.contains(id));
                vec![SessionEvent::Assistant { content: list(&m["content"]).filter_map(content).collect(), streamed }]
            }
            "control_response" => {
                let r = &msg["response"]["response"];
                let id = r["message_uuid"].as_str();
                id.map(|id| SessionEvent::Cancelled { id: id.into(), ok: r["cancelled"] == true }).into_iter().collect()
            }
            "user" if msg["isReplay"] == true => {
                msg["uuid"].as_str().map(|id| SessionEvent::Delivered { id: id.into() }).into_iter().collect()
            }
            "user" => {
                let results = list(&msg["message"]["content"]).filter(|b| b["type"] == "tool_result");
                let result = |b: &Value| SessionEvent::ToolResult {
                    id: string(&b["tool_use_id"]),
                    text: flatten(&b["content"]),
                    is_error: b["is_error"] == true,
                };
                results.map(result).collect()
            }
            "control_request" => vec![SessionEvent::Permission {
                request_id: string(&msg["request_id"]),
                tool: string(&asks["tool_name"]),
                tool_id: string(&asks["tool_use_id"]),
                input: read(&asks["input"]),
                description: asks["description"].as_str().map(Into::into),
            }],
            "rate_limit_event" => {
                let windows = &msg["rate_limit_info"]["unifiedWindows"];
                let (session, week) = (&windows["five_hour"], &windows["seven_day"]);
                vec![SessionEvent::Limits(PlanLimits {
                    session: session["utilization"].as_f64(),
                    week: week["utilization"].as_f64(),
                    session_resets: session["resetsAt"].as_i64(),
                    week_resets: week["resetsAt"].as_i64(),
                    at: format::now_ms(),
                })]
            }
            "result" => self.result(msg),
            // A type added later is not an error.
            _ => vec![],
        };
        Parsed { events, reply: None }
    }

    fn system(&mut self, msg: &Value) -> Vec<SessionEvent> {
        match msg["subtype"].as_str().unwrap_or_default() {
            "init" => vec![SessionEvent::Init {
                session_id: string(&msg["session_id"]),
                model: string(&msg["model"]),
                mcp: list(&msg["mcp_servers"]).filter_map(|m| McpServer::deserialize(m).ok()).collect(),
                commands: read(&msg["slash_commands"]),
                agents: read(&msg["agents"]),
            }],
            "thinking_tokens" => vec![SessionEvent::Thinking],
            subtype => self.agent(subtype, msg).into_iter().collect(),
        }
    }

    fn agent(&mut self, subtype: &str, msg: &Value) -> Option<SessionEvent> {
        let id = msg["task_id"].as_str()?.to_string();
        if subtype == "task_started" && msg["task_type"] == "local_agent" {
            self.agents.insert(id.clone());
            return Some(SessionEvent::AgentStarted {
                id,
                name: msg["subagent_type"].as_str().unwrap_or("agent").into(),
                task: string(&msg["description"]),
                background: msg["is_backgrounded"] == true,
            });
        }
        if !self.agents.contains(&id) {
            return None;
        }
        // A state that is not here is not an end.
        let end = |status: &Value| match status.as_str()? {
            "completed" => Some(AgentEnd::Ok),
            "failed" => Some(AgentEnd::Error),
            "stopped" | "killed" => Some(AgentEnd::Stopped),
            _ => None,
        };
        match subtype {
            "task_progress" => {
                let said = [&msg["description"], &msg["last_tool_name"]];
                let doing = said.into_iter().filter_map(Value::as_str).find(|s| !s.is_empty()).unwrap_or("working");
                let actions = msg["usage"]["tool_uses"].as_u64().unwrap_or(0);
                let tokens = msg["usage"]["total_tokens"].as_u64();
                Some(SessionEvent::AgentProgress { id, doing: doing.into(), actions, tokens })
            }
            "task_updated" if msg["patch"]["is_backgrounded"] == true => Some(SessionEvent::AgentBackground { id }),
            "task_updated" => end(&msg["patch"]["status"]).map(|status| SessionEvent::AgentEnded {
                id,
                status,
                report: None,
                tokens: None,
            }),
            "task_notification" => {
                let report = msg["summary"].as_str().map(Into::into);
                let tokens = msg["usage"]["total_tokens"].as_u64();
                end(&msg["status"]).map(|status| SessionEvent::AgentEnded { id, status, report, tokens })
            }
            _ => None,
        }
    }

    fn stream(&mut self, ev: &Value) -> Option<SessionEvent> {
        let block = &ev["content_block"];
        let key = |message: &str| format!("{message}:{}", ev["index"]);
        match (ev["type"].as_str()?, block["type"].as_str()) {
            ("message_start", _) => {
                self.message = string(&ev["message"]["id"]);
                let u: Usage = read(&ev["message"]["usage"]);
                let context_tokens = u.input_tokens + u.cache_read_input_tokens + u.cache_creation_input_tokens;
                Some(SessionEvent::MessageStart { context_tokens })
            }
            ("content_block_start", Some("text")) => {
                self.streamed.insert(self.message.clone());
                Some(SessionEvent::TextStart { key: key(&self.message) })
            }
            ("content_block_start", Some("tool_use")) => {
                Some(SessionEvent::ToolStart { id: string(&block["id"]), name: string(&block["name"]) })
            }
            ("content_block_start", Some("thinking")) => Some(SessionEvent::Thinking),
            // Of each call to the API, so the counters move during a long turn.
            ("message_delta", _) if ev["usage"].is_object() => Some(SessionEvent::Usage(read(&ev["usage"]))),
            ("content_block_delta", _) if ev["delta"]["type"] == "text_delta" => {
                Some(SessionEvent::TextDelta { key: key(&self.message), text: string(&ev["delta"]["text"]) })
            }
            _ => None,
        }
    }

    fn result(&mut self, msg: &Value) -> Vec<SessionEvent> {
        let used = msg["modelUsage"].as_object();
        let totals: BTreeMap<String, ModelTokens> =
            used.into_iter().flatten().map(|(name, tokens)| (name.clone(), read(tokens))).collect();
        let share = |(name, now): (&String, &ModelTokens)| {
            let before = self.totals.get(name).copied().unwrap_or_default();
            let turn = ModelTokens {
                input_tokens: now.input_tokens.saturating_sub(before.input_tokens),
                output_tokens: now.output_tokens.saturating_sub(before.output_tokens),
                cache_read_input_tokens: now.cache_read_input_tokens.saturating_sub(before.cache_read_input_tokens),
                cache_creation_input_tokens: now
                    .cache_creation_input_tokens
                    .saturating_sub(before.cache_creation_input_tokens),
            };
            (name.clone(), turn)
        };
        let turn_tokens = totals.iter().map(share).collect();
        self.totals = totals;
        let text = msg["result"].as_str();
        let report = text.and_then(|t| plan::read_report(t, chrono::Local::now())).map(SessionEvent::LimitsReport);
        let result = SessionEvent::Result {
            session_id: string(&msg["session_id"]),
            is_error: msg["is_error"] == true,
            text: text.map(Into::into),
            usage: read(&msg["usage"]),
            context_window: used.and_then(|u| u.values().find_map(|m| m["contextWindow"].as_u64())),
            turn_tokens,
        };
        report.into_iter().chain([result]).collect()
    }
}

fn content(block: &Value) -> Option<Content> {
    match block["type"].as_str()? {
        "text" => Some(Content::Text(string(&block["text"]))),
        "tool_use" => Some(Content::ToolUse {
            id: string(&block["id"]),
            name: string(&block["name"]),
            input: read(&block["input"]),
        }),
        _ => None,
    }
}

/// What a tool returned, as text.
fn flatten(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.into();
    }
    let part = |c: &Value| match c["type"].as_str() {
        Some("text") => string(&c["text"]),
        Some("image") => "[image]".into(),
        _ => String::new(),
    };
    list(content).map(part).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use SessionEvent as E;

    fn one(msg: Value) -> Vec<E> {
        Parser::default().parse(&msg).events
    }

    #[test]
    fn init_with_and_without_its_optional_fields() {
        let full = json!({"type": "system", "subtype": "init", "session_id": "s", "model": "m", "mcp_servers": [{"name": "x", "status": "connected"}], "slash_commands": ["compact"]});
        let mcp = vec![McpServer { name: "x".into(), status: "connected".into() }];
        assert_eq!(
            one(full),
            [E::Init {
                session_id: "s".into(),
                model: "m".into(),
                mcp,
                commands: vec!["compact".into()],
                agents: vec![]
            }]
        );
        let bare = json!({"type": "system", "subtype": "init", "session_id": "s"});
        assert_eq!(
            one(bare),
            [E::Init { session_id: "s".into(), model: String::new(), mcp: vec![], commands: vec![], agents: vec![] }]
        );
        assert_eq!(one(json!({"type": "system", "subtype": "thinking_tokens"})), [E::Thinking]);
        assert_eq!(one(json!({"type": "system", "subtype": "hook_started"})), []);
    }

    #[test]
    fn a_message_as_it_is_written() {
        let mut p = Parser::default();
        let mut ev = |event: Value| p.parse(&json!({"type": "stream_event", "event": event})).events;
        let usage = json!({"input_tokens": 10, "cache_read_input_tokens": 200, "cache_creation_input_tokens": 5});
        let start = json!({"type": "message_start", "message": {"id": "m1", "usage": usage}});
        assert_eq!(ev(start), [E::MessageStart { context_tokens: 215 }]);
        let open =
            |index: u32, block: Value| json!({"type": "content_block_start", "index": index, "content_block": block});
        assert_eq!(ev(open(0, json!({"type": "text"}))), [E::TextStart { key: "m1:0".into() }]);
        let delta = |d: Value| json!({"type": "content_block_delta", "index": 0, "delta": d});
        assert_eq!(
            ev(delta(json!({"type": "text_delta", "text": "hi"}))),
            [E::TextDelta { key: "m1:0".into(), text: "hi".into() }]
        );
        assert_eq!(ev(delta(json!({"type": "input_json_delta", "partial_json": "{"}))), []);
        let tool = json!({"type": "tool_use", "id": "t1", "name": "Edit"});
        assert_eq!(ev(open(1, tool)), [E::ToolStart { id: "t1".into(), name: "Edit".into() }]);
        assert_eq!(ev(open(2, json!({"type": "thinking"}))), [E::Thinking]);
        let used = Usage { output_tokens: 42, ..Usage::default() };
        assert_eq!(ev(json!({"type": "message_delta", "usage": {"output_tokens": 42}})), [E::Usage(used)]);
        assert_eq!(ev(json!({"type": "message_delta"})), []);
        // Only the message whose text came in parts is marked.
        let mut whole = |id: &str| {
            let message =
                json!({"id": id, "content": [{"type": "text", "text": "hi"}, {"type": "thinking", "thinking": "x"}]});
            p.parse(&json!({"type": "assistant", "message": message})).events
        };
        let said = |streamed| [E::Assistant { content: vec![Content::Text("hi".into())], streamed }];
        assert_eq!((whole("m1"), whole("m2")), (said(true).into(), said(false).into()));
    }

    #[test]
    fn results_of_tools() {
        let blocks = json!([
            {"type": "tool_result", "tool_use_id": "a", "content": "ok"},
            {"type": "tool_result", "tool_use_id": "b", "is_error": true, "content": [{"type": "text", "text": "bad"}, {"type": "image"}]},
            {"type": "text", "text": "ignored"},
        ]);
        let result = |id: &str, text: &str, is_error| E::ToolResult { id: id.into(), text: text.into(), is_error };
        let events = one(json!({"type": "user", "message": {"content": blocks}}));
        assert_eq!(events, [result("a", "ok", false), result("b", "bad\n[image]", true)]);
        assert_eq!(one(json!({"type": "user", "message": {"content": "hi"}})), []);
    }

    #[test]
    fn a_permission_is_read_even_from_a_subagent_and_the_unknown_is_answered() {
        let ask = json!({"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "ls"}});
        let events =
            one(json!({"type": "control_request", "parent_tool_use_id": "p", "request_id": "r", "request": ask}));
        let E::Permission { request_id, tool, tool_id, input, .. } = &events[0] else { panic!("{events:?}") };
        assert_eq!(
            (request_id.as_str(), tool.as_str(), tool_id.as_str(), &input["command"]),
            ("r", "Bash", "", &json!("ls"))
        );
        let other = Parser::default()
            .parse(&json!({"type": "control_request", "request_id": "r2", "request": {"subtype": "hook_callback"}}));
        assert!(other.events.is_empty());
        assert_eq!(
            other.reply.unwrap()["response"],
            json!({"subtype": "error", "request_id": "r2", "error": "unsupported"})
        );
    }

    #[test]
    fn limits_of_the_plan() {
        let windows = json!({"five_hour": {"utilization": 0.4, "resetsAt": 111}, "seven_day": {"utilization": 0.1, "resetsAt": 222}});
        let events = one(json!({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows": windows}}));
        let E::Limits(l) = &events[0] else { panic!("{events:?}") };
        assert_eq!((l.session, l.week, l.session_resets, l.week_resets), (Some(0.4), Some(0.1), Some(111), Some(222)));
        assert!(matches!(
            &one(json!({"type": "rate_limit_event"}))[0],
            E::Limits(PlanLimits { session: None, week: None, .. })
        ));
    }

    #[test]
    fn each_turn_gets_only_its_share_of_the_tokens() {
        let mut p = Parser::default();
        let mut turn = |input: u64, output: u64| {
            let used = json!({"x": {"inputTokens": input, "outputTokens": output, "contextWindow": 200_000}});
            let msg = json!({"type": "result", "session_id": "s", "result": {"odd": 1}, "is_error": true, "modelUsage": used});
            let mut events = p.parse(&msg).events;
            let Some(E::Result { turn_tokens, context_window: Some(200_000), text: None, is_error: true, .. }) =
                events.pop()
            else {
                panic!("{events:?}")
            };
            (turn_tokens["x"].input_tokens, turn_tokens["x"].output_tokens)
        };
        assert_eq!([turn(100, 40), turn(130, 70), turn(10, 10)], [(100, 40), (30, 30), (0, 0)]);
    }

    #[test]
    fn a_usage_report_updates_the_limits_before_the_result() {
        let events = one(json!({"type": "result", "session_id": "s", "result": "Current session: 38% used"}));
        assert!(matches!(&events[..], [E::LimitsReport(PlanLimits { session: Some(_), .. }), E::Result { .. }]));
    }

    #[test]
    fn noise_and_what_subagents_say() {
        for msg in [
            json!(null),
            json!(42),
            json!({}),
            json!({"type": "new_2027"}),
            json!({"type": "stream_event"}),
            json!({"type": "assistant", "parent_tool_use_id": "p", "message": {"id": "m", "content": []}}),
        ] {
            assert_eq!(one(msg.clone()), [], "{msg}");
        }
    }

    #[test]
    fn agents_from_start_to_report_and_a_shell_is_not_one() {
        let mut p = Parser::default();
        let mut task = |id: &str, subtype: &str, extra: Value| {
            let mut msg = json!({"type": "system", "subtype": subtype, "task_id": id});
            msg.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            p.parse(&msg).events
        };
        let id = || "a".to_string();
        let start = json!({"task_type": "local_agent", "subagent_type": "team-reader", "description": "Read", "is_backgrounded": true});
        assert_eq!(
            task("a", "task_started", start),
            [E::AgentStarted { id: id(), name: "team-reader".into(), task: "Read".into(), background: true }]
        );
        let step = json!({"description": "", "last_tool_name": "Read", "usage": {"tool_uses": 2, "total_tokens": 900}});
        assert_eq!(
            task("a", "task_progress", step),
            [E::AgentProgress { id: id(), doing: "Read".into(), actions: 2, tokens: Some(900) }]
        );
        assert_eq!(
            task("a", "task_updated", json!({"patch": {"is_backgrounded": true}})),
            [E::AgentBackground { id: id() }]
        );
        assert_eq!(task("a", "task_updated", json!({"patch": {"status": "running"}})), []);
        let killed = E::AgentEnded { id: id(), status: AgentEnd::Stopped, report: None, tokens: None };
        assert_eq!(task("a", "task_updated", json!({"patch": {"status": "killed"}})), [killed]);
        let done = E::AgentEnded { id: id(), status: AgentEnd::Ok, report: Some("found".into()), tokens: Some(4673) };
        assert_eq!(
            task(
                "a",
                "task_notification",
                json!({"status": "completed", "summary": "found", "usage": {"total_tokens": 4673}})
            ),
            [done]
        );
        assert_eq!(task("b", "task_started", json!({"task_type": "local_bash"})), []);
        assert_eq!(task("b", "task_notification", json!({"status": "completed"})), []);
    }

    #[test]
    fn messages_sent_during_a_turn() {
        let taken = json!({"type": "user", "isReplay": true, "uuid": "u", "message": {"content": "more"}});
        assert_eq!(one(taken), [E::Delivered { id: "u".into() }]);
        let answer =
            json!({"type": "control_response", "response": {"response": {"cancelled": true, "message_uuid": "u"}}});
        assert_eq!(one(answer), [E::Cancelled { id: "u".into(), ok: true }]);
        assert_eq!(one(json!({"type": "control_response", "response": {"subtype": "success"}})), []);
    }
}
