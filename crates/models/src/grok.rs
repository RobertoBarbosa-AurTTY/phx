//! Grok, spoken to over ACP (JSON-RPC on stdin and stdout), one process per tab. It asks before it edits or runs something,
//! and its tools get the names and inputs of Claude Code, so that diffs, undo and "always allow" work the same.
use phx_base::process::Talk;
use phx_base::{format, shell, text};
use phx_domain::model::GROK_PREFIX;
use phx_domain::session::*;
use phx_domain::state::Task;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

const LOGIN: &str = "Grok is not logged in: run `grok login --device-auth` in a terminal.";

/// An MCP server given to the session.
#[derive(Clone, Debug)]
pub struct Mcp {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub cwd: PathBuf,
    /// `grok` for its default, or `grok:<model>`.
    pub model: String,
    pub effort: String,
    /// The tab's session, with its prefix.
    pub resume: Option<String>,
    /// ACP has no system prompt: this goes with the first message of a new conversation.
    pub instructions: String,
    pub mcp: Vec<Mcp>,
}

fn arguments(model: &str, effort: &str) -> Vec<String> {
    let mut args = vec!["agent".to_string()];
    if model != "grok" {
        args.extend(["-m".into(), model.strip_prefix("grok:").unwrap_or(model).into()]);
    }
    // By itself Grok reasons at "high", which spends the weekly limit fast.
    if ["low", "medium", "high"].contains(&effort) {
        args.extend(["--reasoning-effort".into(), effort.into()]);
    }
    args.push("stdio".into());
    args
}

/// Starts the program; `emit` gets its events until it ends.
pub fn start(options: Options, emit: impl Fn(SessionEvent) + Send + Sync + Clone + 'static) -> Session {
    start_as("grok", vec![], options, emit)
}

fn start_as(
    program: &str,
    mut args: Vec<String>,
    options: Options,
    emit: impl Fn(SessionEvent) + Send + Sync + Clone + 'static,
) -> Session {
    let (tx, mut orders) = mpsc::unbounded_channel();
    let (alive, gone) = watch::channel(());
    args.extend(arguments(&options.model, &options.effort));
    let mut command = shell::command(program);
    command.args(args).current_dir(&options.cwd);
    tokio::spawn(async move {
        let _alive = alive;
        let mut talk = match Talk::start(command) {
            Ok(talk) => talk,
            Err(e) => return emit(SessionEvent::Exit { error: Some(format!("could not start grok: {e}")) }),
        };
        let mut acp = Acp::new(options);
        loop {
            for message in acp.out.drain(..) {
                talk.write(&message);
            }
            for event in acp.events.drain(..) {
                if matches!(event, SessionEvent::Result { .. }) {
                    let emit = emit.clone();
                    tokio::spawn(async move { usage().await.map(|limits| emit(SessionEvent::Limits(limits))) });
                }
                emit(event);
            }
            if acp.failed {
                talk.stop().await;
                return;
            }
            tokio::select! {
                order = orders.recv() => match order {
                    None | Some(ToSession::Stop) => {
                        talk.stop().await;
                        return;
                    }
                    Some(order) => acp.order(order),
                },
                message = talk.next() => match message {
                    Some(message) => acp.handle(message),
                    None => break,
                },
            }
        }
        orders.close();
        let end = talk.ended().await;
        let errors: Vec<&str> = end.stderr.lines().filter(|l| !l.to_lowercase().contains("new version of")).collect();
        let error = Some(errors.join("\n").trim().to_string()).filter(|e| end.code != Some(0) && !e.is_empty());
        emit(SessionEvent::Exit { error });
    });
    Session { tx, gone }
}

/// What the answer to each of our calls is about.
enum Call {
    Initialize,
    Authenticate,
    Resume(String),
    New,
    Prompt,
}

struct Asked {
    id: Value,
    options: Vec<Value>,
    input: Input,
}

/// The conversation with the program: messages in, messages and events out. It touches no process.
struct Acp {
    options: Options,
    out: Vec<Value>,
    events: Vec<SessionEvent>,
    /// It could not open a session: the process has no use.
    failed: bool,
    last_id: u64,
    calls: HashMap<u64, Call>,
    session: Option<String>,
    /// Sent before the session was open.
    waiting: Vec<UserContent>,
    needs_instructions: bool,
    turn: u32,
    part: u32,
    text_open: bool,
    thinking: bool,
    context_window: Option<u64>,
    /// Tools already on screen: later updates do not repeat them.
    shown: HashSet<String>,
    permissions: HashMap<String, Asked>,
}

impl Acp {
    fn new(options: Options) -> Self {
        let mut acp = Self {
            options,
            out: vec![],
            events: vec![],
            failed: false,
            last_id: 0,
            calls: HashMap::new(),
            session: None,
            waiting: vec![],
            needs_instructions: false,
            turn: 0,
            part: 0,
            text_open: false,
            thinking: false,
            context_window: None,
            shown: HashSet::new(),
            permissions: HashMap::new(),
        };
        let none = json!({"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false});
        acp.call(Call::Initialize, "initialize", json!({"protocolVersion": 1, "clientCapabilities": none}));
        acp
    }

    fn call(&mut self, what: Call, method: &str, params: Value) {
        self.last_id += 1;
        self.calls.insert(self.last_id, what);
        self.out.push(json!({"jsonrpc": "2.0", "id": self.last_id, "method": method, "params": params}));
    }

    // ---- what phx asks

    fn order(&mut self, order: ToSession) {
        match order {
            ToSession::Send { content, .. } => {
                self.turn += 1;
                self.part = 0;
                (self.text_open, self.thinking) = (false, false);
                self.waiting.push(content);
                self.send_waiting();
            }
            ToSession::Respond { request_id, decision } => self.respond(&request_id, decision),
            ToSession::Interrupt => {
                if let Some(id) = &self.session {
                    self.out.push(json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": id}}));
                }
            }
            // Grok takes nothing in during a turn, so there is nothing to take back.
            ToSession::Cancel { .. } | ToSession::StopAgent { .. } | ToSession::Stop => {}
        }
    }

    fn send_waiting(&mut self) {
        let Some(id) = self.session.clone() else { return };
        for content in std::mem::take(&mut self.waiting) {
            let mut prompt = vec![];
            if std::mem::take(&mut self.needs_instructions) && !self.options.instructions.is_empty() {
                let text = format!(
                    "<agent_instructions>\nFollow these instructions in the whole conversation.\n\n{}\n</agent_instructions>",
                    self.options.instructions
                );
                prompt.push(json!({"type": "text", "text": text}));
            }
            if !content.text.is_empty() {
                prompt.push(json!({"type": "text", "text": content.text}));
            }
            prompt.extend(content.images.iter().map(|i| json!({"type": "image", "data": i.data, "mimeType": i.mime})));
            self.call(Call::Prompt, "session/prompt", json!({"sessionId": id, "prompt": prompt}));
        }
    }

    fn respond(&mut self, request_id: &str, decision: Decision) {
        let Some(asked) = self.permissions.remove(request_id) else { return };
        let edited = matches!(&decision, Decision::Allow { input } if *input != asked.input);
        let kind = if matches!(decision, Decision::Allow { .. }) && !edited { "allow" } else { "reject" };
        let of = |o: &&Value, once: bool| {
            let given = o["kind"].as_str().unwrap_or_default();
            if once { given == format!("{kind}_once") } else { given.starts_with(kind) }
        };
        let option = asked.options.iter().find(|o| of(o, true)).or_else(|| asked.options.iter().find(|o| of(o, false)));
        let outcome = option
            .map_or(json!({"outcome": "cancelled"}), |o| json!({"outcome": "selected", "optionId": o["optionId"]}));
        self.out.push(json!({"jsonrpc": "2.0", "id": asked.id, "result": {"outcome": outcome}}));
        if edited {
            self.part += 1;
            self.text_open = false;
            let text = "⚠ Grok does not accept an action edited before it runs; it was refused. Ask for the change in a message.";
            self.events.push(SessionEvent::TextDelta {
                key: format!("grok:{}:{}:note", self.turn, self.part),
                text: text.into(),
            });
        }
    }

    // ---- what the program says

    fn handle(&mut self, message: Value) {
        let params = &message["params"];
        match message["method"].as_str() {
            None => {
                if let Some(call) = message["id"].as_u64().and_then(|id| self.calls.remove(&id)) {
                    self.answered(call, &message);
                }
            }
            Some("session/update") => self.update(&params["update"]),
            Some("session/request_permission") => self.permission(message["id"].clone(), params),
            // Extensions of Grok: its models, with the size of the context, and what each turn used.
            Some("_x.ai/models/update") => {
                let models = params["availableModels"].as_array().into_iter().flatten();
                let current = models.into_iter().find(|m| m["modelId"] == params["currentModelId"]);
                let size = current.and_then(|m| m["_meta"]["totalContextTokens"].as_u64());
                self.context_window = size.or(self.context_window);
            }
            Some("_x.ai/session_notification") if params["update"]["sessionUpdate"] == "turn_completed" => {
                let n = |key: &str| params["update"]["usage"][key].as_u64().unwrap_or(0);
                let cached = n("cachedReadTokens");
                self.events.push(SessionEvent::Usage(Usage {
                    input_tokens: n("inputTokens").saturating_sub(cached),
                    cache_read_input_tokens: cached,
                    output_tokens: n("outputTokens"),
                    cache_creation_input_tokens: 0,
                }));
            }
            // Any other request must be answered, or the program waits for it.
            Some(_) if !message["id"].is_null() => {
                self.out.push(json!({"jsonrpc": "2.0", "id": message["id"], "error": {"code": -32601, "message": "not supported"}}));
            }
            Some(_) => {}
        }
    }

    /// initialize → authenticate → resume, or a new session.
    fn answered(&mut self, call: Call, message: &Value) {
        let error = message.get("error").map(error_text);
        let (cwd, mcp) = (json!(self.options.cwd), self.servers());
        match (call, error) {
            (Call::Initialize, None) => {
                self.call(Call::Authenticate, "authenticate", json!({"methodId": "cached_token"}))
            }
            (Call::Authenticate, None) => {
                match self.options.resume.as_deref().and_then(|r| r.strip_prefix(GROK_PREFIX)) {
                    Some(id) => self.call(
                        Call::Resume(id.into()),
                        "session/resume",
                        json!({"sessionId": id, "cwd": cwd, "mcpServers": mcp}),
                    ),
                    None => self.call(Call::New, "session/new", json!({"cwd": cwd, "mcpServers": mcp})),
                }
            }
            (Call::Resume(id), None) => self.opened(id),
            (Call::Resume(_), Some(_)) => self.call(Call::New, "session/new", json!({"cwd": cwd, "mcpServers": mcp})),
            (Call::New, None) => {
                self.needs_instructions = true;
                self.opened(message["result"]["sessionId"].as_str().unwrap_or_default().into());
            }
            (Call::Prompt, error) => self.end_turn(error),
            (Call::Authenticate, Some(_)) => self.fail(LOGIN.into()),
            (Call::New, Some(e)) if ["auth", "login", "sign"].iter().any(|w| e.to_lowercase().contains(w)) => {
                self.fail(LOGIN.into())
            }
            (_, Some(e)) => self.fail(e),
        }
    }

    fn servers(&self) -> Value {
        let env = |m: &Mcp| m.env.iter().map(|(name, value)| json!({"name": name, "value": value})).collect::<Vec<_>>();
        self.options
            .mcp
            .iter()
            .map(|m| json!({"name": m.name, "command": m.command, "args": m.args, "env": env(m)}))
            .collect()
    }

    fn opened(&mut self, id: String) {
        let session_id = format!("{GROK_PREFIX}{id}");
        self.session = Some(id);
        self.events.push(SessionEvent::Init {
            session_id,
            model: "grok".into(),
            mcp: vec![],
            commands: vec![],
            agents: vec![],
        });
        self.send_waiting();
    }

    fn fail(&mut self, why: String) {
        self.failed = true;
        self.end_turn(Some(why));
    }

    fn end_turn(&mut self, error: Option<String>) {
        self.events.push(SessionEvent::Result {
            session_id: self.session.as_ref().map(|id| format!("{GROK_PREFIX}{id}")).unwrap_or_default(),
            is_error: error.is_some(),
            text: error,
            usage: Usage::default(),
            context_window: self.context_window,
            turn_tokens: Default::default(),
        });
    }

    fn update(&mut self, u: &Value) {
        match u["sessionUpdate"].as_str().unwrap_or_default() {
            "usage_update" => {
                self.context_window = u["size"].as_u64().or(self.context_window);
                self.events.extend(u["used"].as_u64().map(|tokens| SessionEvent::Context { tokens }));
            }
            // All of it each time, whatever its tool was called with.
            "plan" => {
                let task = |e: &Value| Task {
                    content: e["content"].as_str().unwrap_or_default().into(),
                    status: serde_json::from_value(e["status"].clone()).unwrap_or_default(),
                    ..Task::default()
                };
                let entries = u["entries"].as_array().into_iter().flatten();
                self.events.push(SessionEvent::Tasks(entries.map(task).collect()));
            }
            "agent_thought_chunk" => {
                if !std::mem::replace(&mut self.thinking, true) {
                    self.events.push(SessionEvent::Thinking);
                }
            }
            "agent_message_chunk" => {
                let Some(text) = u["content"]["text"].as_str().filter(|t| !t.is_empty()) else { return };
                let key = format!("grok:{}:{}", self.turn, self.part);
                if !std::mem::replace(&mut self.text_open, true) {
                    self.events.push(SessionEvent::TextStart { key: key.clone() });
                }
                self.thinking = false;
                self.events.push(SessionEvent::TextDelta { key, text: text.into() });
            }
            "tool_call" | "tool_call_update" => {
                let Some(id) = u["toolCallId"].as_str() else { return };
                if !self.shown.contains(id)
                    && let Some((name, input)) = tool_of(u)
                {
                    self.show_tool(id, name, input);
                }
                let status = u["status"].as_str().unwrap_or_default();
                if matches!(status, "completed" | "failed") {
                    let is_error = status == "failed";
                    self.events.push(SessionEvent::ToolResult { id: id.into(), text: result_text(u), is_error });
                }
            }
            _ => {}
        }
    }

    fn show_tool(&mut self, id: &str, name: String, input: Input) {
        self.shown.insert(id.into());
        self.text_open = false;
        self.part += 1;
        self.events.push(SessionEvent::ToolStart { id: id.into(), name: name.clone() });
        let content = vec![Content::ToolUse { id: id.into(), name, input }];
        self.events.push(SessionEvent::Assistant { content, streamed: true });
    }

    fn permission(&mut self, rpc_id: Value, params: &Value) {
        let call = &params["toolCall"];
        let tool_id = call["toolCallId"].as_str().unwrap_or_default().to_string();
        let title = call["title"].as_str();
        let (tool, input) = tool_of(call).unwrap_or_else(|| (title.unwrap_or("tool").into(), Input::new()));
        if !self.shown.contains(&tool_id) {
            self.show_tool(&tool_id, tool.clone(), input.clone());
        }
        let request_id = format!("grok-{rpc_id}-{tool_id}");
        let options = params["options"].as_array().cloned().unwrap_or_default();
        self.permissions.insert(request_id.clone(), Asked { id: rpc_id, options, input: input.clone() });
        self.events.push(SessionEvent::Permission {
            request_id,
            tool,
            tool_id,
            input,
            description: title.map(Into::into),
        });
    }
}

/// The tool and its input, as Claude Code names them; `None` while the call has nothing to show yet.
fn tool_of(call: &Value) -> Option<(String, Input)> {
    let mut raw = call["rawInput"].as_object().filter(|o| !o.is_empty())?.clone();
    raw.remove("variant");
    let name = call["_meta"]["x.ai/tool"]["name"].as_str().or(call["title"].as_str()).unwrap_or("tool");
    let mut pick = |keys: &[(&str, &str)]| {
        let found = keys.iter().filter_map(|(to, from)| Some((to.to_string(), raw.remove(*from)?)));
        found.collect::<Input>()
    };
    let same = |k: &'static str| (k, k);
    Some(match name {
        "write" => ("Write".into(), pick(&[same("file_path"), same("content")])),
        "search_replace" => {
            ("Edit".into(), pick(&[same("file_path"), same("old_string"), same("new_string"), same("replace_all")]))
        }
        "read_file" => ("Read".into(), pick(&[("file_path", "target_file")])),
        "run_terminal_command" => ("Bash".into(), pick(&[same("command"), same("description")])),
        other => (other.into(), raw),
    })
}

fn result_text(u: &Value) -> String {
    let parts = u["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "content");
    let text: Vec<&str> = parts.filter_map(|c| c["content"]["text"].as_str()).filter(|t| !t.is_empty()).collect();
    if !text.is_empty() {
        return text.join("\n");
    }
    let raw = &u["rawOutput"];
    raw["output_for_prompt"].as_str().or(raw["content"].as_str()).unwrap_or_default().into()
}

/// The message often says only "Internal error": the cause is in its data.
fn error_text(error: &Value) -> String {
    let said = error["data"]["message"].as_str().or(error["message"].as_str());
    text::head(said.unwrap_or("Grok failed"), 2000).into()
}

/// The week of the plan; `None` when Grok cannot tell.
pub async fn usage() -> Option<PlanLimits> {
    let out = shell::output("grok", &["usage", "--json"], None, Duration::from_secs(30)).await?;
    let u: Value = serde_json::from_str(&out).ok().filter(|u: &Value| u["status"] == "ok")?;
    let resets = u["resetsAt"].as_str().and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok());
    Some(PlanLimits {
        week: Some(u["usedPercent"].as_f64()? / 100.0),
        week_resets: resets.map(|at| at.timestamp()),
        at: format::now_ms(),
        ..PlanLimits::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options {
            cwd: "/w".into(),
            model: "grok".into(),
            instructions: "You are the TUTOR.".into(),
            ..Options::default()
        }
    }
    fn say(acp: &mut Acp, text: &str) {
        let content = UserContent { text: text.into(), images: vec![] };
        acp.order(ToSession::Send { content, uuid: String::new() });
    }
    /// Answers the calls until none is waiting; gives the prompts that went out.
    fn settle(acp: &mut Acp) -> Vec<Vec<String>> {
        let mut prompts = vec![];
        while !acp.out.is_empty() {
            for m in std::mem::take(&mut acp.out) {
                let result = if m["method"] == "session/new" { json!({"sessionId": "abc"}) } else { json!({}) };
                if m["method"] == "session/prompt" {
                    let texts = m["params"]["prompt"].as_array().unwrap().iter();
                    prompts.push(texts.map(|b| b["text"].as_str().unwrap().to_string()).collect());
                }
                acp.handle(json!({"id": m["id"], "result": result}));
            }
        }
        prompts
    }
    fn update(acp: &mut Acp, update: Value) {
        acp.handle(json!({"method": "session/update", "params": {"update": update}}));
    }

    #[test]
    fn the_effort_reaches_grok_when_it_knows_it() {
        assert_eq!(arguments("grok", "low"), ["agent", "--reasoning-effort", "low", "stdio"]);
        assert_eq!(arguments("grok:fast", "max"), ["agent", "-m", "fast", "stdio"]);
    }

    #[test]
    fn the_instructions_go_once_and_never_to_a_resumed_conversation() {
        let mut acp = Acp::new(options());
        say(&mut acp, "hi");
        let first = settle(&mut acp);
        assert!(first[0][0].contains("You are the TUTOR.") && first[0][1] == "hi");
        assert!(matches!(&acp.events[0], SessionEvent::Init { session_id, .. } if session_id == "grok:abc"));
        say(&mut acp, "more");
        assert_eq!(settle(&mut acp), [["more"]]);
        let mut acp = Acp::new(Options { resume: Some("grok:old".into()), ..options() });
        say(&mut acp, "hi");
        assert_eq!(settle(&mut acp), [["hi"]]);
    }

    #[test]
    fn its_plan_is_the_list_of_tasks() {
        let mut acp = Acp::new(options());
        acp.events.clear();
        let entry = |content: &str, status: &str| json!({"content": content, "priority": "medium", "status": status});
        update(
            &mut acp,
            json!({"sessionUpdate": "plan", "entries": [entry("a", "completed"), entry("b", "in_progress")]}),
        );
        let [SessionEvent::Tasks(tasks)] = &acp.events[..] else { panic!("{:?}", acp.events) };
        use phx_domain::state::TaskStatus::*;
        assert_eq!(
            tasks.iter().map(|t| (t.content.as_str(), t.status)).collect::<Vec<_>>(),
            [("a", Completed), ("b", InProgress)]
        );
    }

    #[test]
    fn text_tools_and_the_size_of_the_context() {
        let mut acp = Acp::new(options());
        say(&mut acp, "hi");
        settle(&mut acp);
        acp.events.clear();
        update(&mut acp, json!({"sessionUpdate": "usage_update", "used": 90, "size": 256}));
        let text = |t: &str| json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": t}});
        update(&mut acp, text("a"));
        let call = json!({"sessionUpdate": "tool_call", "toolCallId": "t", "title": "x", "_meta": {"x.ai/tool": {"name": "read_file"}}, "rawInput": {"variant": "v", "target_file": "a.rs"}});
        update(&mut acp, call.clone());
        update(&mut acp, call);
        update(
            &mut acp,
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "failed", "rawOutput": {"content": "no"}}),
        );
        update(&mut acp, text("b"));
        let input: Input = [("file_path".to_string(), json!("a.rs"))].into_iter().collect();
        assert_eq!(
            acp.events,
            [
                SessionEvent::Context { tokens: 90 },
                SessionEvent::TextStart { key: "grok:1:0".into() },
                SessionEvent::TextDelta { key: "grok:1:0".into(), text: "a".into() },
                SessionEvent::ToolStart { id: "t".into(), name: "Read".into() },
                SessionEvent::Assistant {
                    content: vec![Content::ToolUse { id: "t".into(), name: "Read".into(), input }],
                    streamed: true
                },
                SessionEvent::ToolResult { id: "t".into(), text: "no".into(), is_error: true },
                SessionEvent::TextStart { key: "grok:1:1".into() },
                SessionEvent::TextDelta { key: "grok:1:1".into(), text: "b".into() },
            ]
        );
        assert_eq!(acp.context_window, Some(256));
    }

    #[test]
    fn an_edited_action_is_refused() {
        let mut acp = Acp::new(options());
        settle(&mut acp);
        let ask = |acp: &mut Acp| {
            let options = json!([{"kind": "allow_always", "optionId": "all"}, {"kind": "allow_once", "optionId": "yes"}, {"kind": "reject_once", "optionId": "no"}]);
            let call = json!({"toolCallId": "t", "title": "run_terminal_command", "rawInput": {"command": "ls"}});
            acp.handle(json!({"id": 5, "method": "session/request_permission", "params": {"toolCall": call, "options": options}}));
        };
        let answer = |acp: &mut Acp, command: &str| {
            let input = json!({"command": command}).as_object().unwrap().clone();
            acp.order(ToSession::Respond { request_id: "grok-5-t".into(), decision: Decision::Allow { input } });
            acp.out.pop().unwrap()["result"]["outcome"]["optionId"].clone()
        };
        ask(&mut acp);
        assert_eq!(answer(&mut acp, "ls"), "yes");
        ask(&mut acp);
        assert_eq!(answer(&mut acp, "rm x"), "no");
        assert!(matches!(acp.events.last(), Some(SessionEvent::TextDelta { .. })), "and it says so");
    }

    #[test]
    fn a_login_that_is_missing_is_said_and_ends_it() {
        let mut acp = Acp::new(options());
        acp.handle(json!({"id": 1, "result": {}}));
        acp.handle(json!({"id": 2, "error": {"message": "x"}}));
        assert!(acp.failed && matches!(&acp.events[0], SessionEvent::Result { text: Some(t), .. } if t == LOGIN));
    }

    #[tokio::test]
    async fn a_real_process_from_start_to_stop() {
        const FAKE: &str = r#"while read -r line; do
            id=$(printf %s "$line" | sed -E 's/.*"id":([0-9]+).*/\1/')
            echo "{\"id\":$id,\"result\":{\"sessionId\":\"abc\"}}"
        done"#;
        let (tx, mut events) = mpsc::unbounded_channel();
        let args = vec!["-c".into(), FAKE.into()];
        let session = start_as("sh", args, Options { cwd: "/".into(), ..options() }, move |e| drop(tx.send(e)));
        session
            .tell(ToSession::Send { content: UserContent { text: "hi".into(), images: vec![] }, uuid: String::new() });
        while !matches!(events.recv().await.unwrap(), SessionEvent::Result { is_error: false, .. }) {}
        session.tell(ToSession::Stop);
        session.clone().ended().await;
        assert!(!session.running());
        let missing = start_as("/nonexistent", vec![], options(), |e| {
            assert!(matches!(e, SessionEvent::Exit { error: Some(_) }))
        });
        missing.ended().await;
    }
}
