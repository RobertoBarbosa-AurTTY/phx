//! One Claude Code process per tab, spoken to in stream-json. It asks phx before it acts (`--permission-prompt-tool stdio`).
use crate::mcp;
use crate::stream::Parser;
use phx_base::{env, process::Talk, shell};
use phx_domain::session::*;
use phx_domain::{always_ask, team};
use phx_models::proxy;
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use tokio::sync::{mpsc, watch};

/// Who answers inside Claude Code.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Through {
    #[default]
    Claude,
    Deepseek(String),
    /// `prune`: old tool outputs are cut from each request.
    Free {
        model: String,
        prune: bool,
    },
}

impl Through {
    /// Points Claude Code at phx's proxy.
    async fn env(&self) -> std::io::Result<Vec<(&'static str, String)>> {
        match self {
            Self::Claude => Ok(vec![]),
            Self::Deepseek(model) => proxy::deepseek_env(model).await,
            Self::Free { model, prune } => proxy::free_env(model, *prune).await,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub cwd: PathBuf,
    pub resume: Option<String>,
    /// Resume only up to this message, in a new session: how an edited prompt is sent again.
    pub resume_at: Option<String>,
    pub model: String,
    pub effort: String,
    /// Conversation only, without tools.
    pub chat: bool,
    /// Added to Claude Code's own system prompt.
    pub system_prompt: String,
    pub through: Through,
    /// Do not read `.env` files.
    pub protect_secrets: bool,
    pub tickets: bool,
    pub memory: bool,
    pub radar: bool,
    /// The orchestrator's helpers.
    pub deepseek: bool,
    /// The graph of the code, in a project that has one.
    pub codegraph: bool,
    pub codetrust: bool,
    /// A work project: its code does not go out.
    pub no_code_delegation: bool,
    /// The server of the books, when it is installed.
    pub library: Option<Value>,
    /// May start agents, with phx's limit.
    pub agents: bool,
    /// Those of the team.
    pub team: Option<Value>,
}

fn arguments(o: &Options) -> Vec<String> {
    let mut args: Vec<String> = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"]
        .into_iter()
        .chain([
            "--include-partial-messages",
            "--replay-user-messages",
            "--permission-prompt-tool",
            "stdio",
            "--settings",
        ])
        .map(Into::into)
        .collect();
    args.push(always_ask::ask_settings());
    let mut add = |flag: &str, value: &str| args.extend([flag.to_string(), value.to_string()]);
    if let Some(id) = &o.resume {
        add("--resume", id);
        if let Some(at) = &o.resume_at {
            add("--resume-session-at", at);
            args.push("--fork-session".into());
        }
    }
    let mut add = |flag: &str, value: &str| args.extend([flag.to_string(), value.to_string()]);
    for (flag, value) in [("--model", &o.model), ("--effort", &o.effort), ("--append-system-prompt", &o.system_prompt)]
    {
        if !value.is_empty() {
            add(flag, value);
        }
    }
    if o.chat {
        add("--tools", "");
    }
    // The start of every request stays the same, so the provider's cache can serve it: what is of this computer goes in the
    // first message, and the system prompt is recorded once.
    add("--system-prompt-snapshot", "on");
    if let Some(team) = o.team.as_ref().filter(|_| o.agents && !o.chat) {
        add("--agents", &team.to_string());
    }
    args.push("--exclude-dynamic-system-prompt-sections".into());
    // One flag each: a second one would replace the first.
    let mut servers = Map::new();
    let mut allowed: Vec<String> = vec![];
    let mut denied: Vec<&str> = vec![];
    for (server, on) in [
        (mcp::Server::Tickets, o.tickets),
        (mcp::Server::Memory, o.memory),
        (mcp::Server::Radar, o.radar),
        (mcp::Server::Deepseek, o.deepseek),
        (mcp::Server::Codegraph, o.codegraph),
        (mcp::Server::Codetrust, o.codetrust),
    ] {
        if on {
            servers.insert(server.name().into(), server.config(&o.cwd));
            allowed.extend(server.allowed().iter().map(|t| format!("mcp__{}__{t}", server.name())));
        }
    }
    if let Some(library) = &o.library {
        servers.insert("library".into(), library.clone());
        allowed.extend(["library_search", "library_books", "library_read"].map(|t| format!("mcp__library__{t}")));
    }
    if !servers.is_empty() {
        args.extend(["--mcp-config".into(), json!({ "mcpServers": servers }).to_string()]);
    }
    if !allowed.is_empty() {
        args.push("--allowedTools".into());
        args.extend(allowed);
    }
    if o.protect_secrets {
        denied.extend(["Read(./.env)", "Read(./.env.*)", "Read(**/.env)", "Read(**/.env.*)"]);
    }
    if !o.agents {
        denied.extend(["Agent", "Task"]);
    }
    if o.deepseek && o.no_code_delegation {
        denied.extend(["mcp__deepseek__delegate_code", "mcp__deepseek__apply_delegation"]);
    }
    if !denied.is_empty() {
        args.push("--disallowedTools".into());
        args.extend(denied.into_iter().map(Into::into));
    }
    args
}

fn message(order: ToSession) -> Option<Value> {
    let id = || uuid::Uuid::new_v4().to_string();
    let control = |request: Value| json!({"type": "control_request", "request_id": id(), "request": request});
    Some(match order {
        ToSession::Send { content, uuid } => {
            let image = |i: &Image| json!({"type": "image", "source": {"type": "base64", "media_type": i.mime, "data": i.data}});
            let content = if content.images.is_empty() {
                json!(content.text)
            } else {
                let text = (!content.text.trim().is_empty()).then(|| json!({"type": "text", "text": content.text}));
                content.images.iter().map(image).chain(text).collect()
            };
            json!({"type": "user", "uuid": uuid, "message": {"role": "user", "content": content}})
        }
        ToSession::Cancel { uuid } => control(json!({"subtype": "cancel_async_message", "message_uuid": uuid})),
        ToSession::Interrupt => control(json!({"subtype": "interrupt"})),
        ToSession::StopAgent { id } => control(json!({"subtype": "stop_task", "task_id": id})),
        ToSession::Respond { request_id, decision } => {
            let decision = match decision {
                Decision::Allow { input } => json!({"behavior": "allow", "updatedInput": input}),
                Decision::Deny { message } => json!({"behavior": "deny", "message": message}),
            };
            let response = json!({"subtype": "success", "request_id": request_id, "response": decision});
            json!({"type": "control_response", "response": response})
        }
        ToSession::Stop => return None,
    })
}

/// Starts the process; `emit` gets its events until it ends. One that is stopped says nothing more.
pub fn start(options: Options, emit: impl Fn(SessionEvent) + Send + 'static) -> Session {
    start_as("claude", options, emit)
}

fn start_as(program: &str, options: Options, emit: impl Fn(SessionEvent) + Send + 'static) -> Session {
    let (tx, mut orders) = mpsc::unbounded_channel();
    let (alive, gone) = watch::channel(());
    let mut command = shell::command(program);
    command.args(arguments(&options)).current_dir(&options.cwd).envs(env::secrets());
    // One memory only, phx's; and the list of tasks, which it does not offer by itself without a screen.
    command.env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1").env("CLAUDE_CODE_ENABLE_TODO_TOOLS", "1");
    if options.agents {
        command.env("CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS", team::MAX_TEAM.to_string());
    }
    tokio::spawn(async move {
        let _alive = alive;
        let started = options.through.env().await.and_then(|env| {
            command.envs(env);
            Talk::start(command)
        });
        let mut talk = match started {
            Ok(talk) => talk,
            Err(e) => {
                orders.close();
                return emit(SessionEvent::Exit { error: Some(format!("could not start claude: {e}")) });
            }
        };
        let mut parser = Parser::default();
        loop {
            tokio::select! {
                order = orders.recv() => match order.and_then(message) {
                    Some(message) => talk.write(&message),
                    None => {
                        talk.stop().await;
                        return;
                    }
                },
                line = talk.next() => {
                    let Some(line) = line else { break };
                    let parsed = parser.parse(&line);
                    parsed.reply.iter().for_each(|reply| talk.write(reply));
                    parsed.events.into_iter().for_each(&emit);
                }
            }
        }
        // Closed before the event: whoever gets it finds a session that no longer runs.
        orders.close();
        let end = talk.ended().await;
        emit(SessionEvent::Exit { error: Some(end.stderr).filter(|e| end.code != Some(0) && !e.is_empty()) });
    });
    Session { tx, gone }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn after<'a>(args: &'a [String], flag: &str) -> Vec<&'a str> {
        let at = args.iter().position(|a| a == flag).unwrap_or(args.len());
        args.iter().skip(at + 1).map(String::as_str).take_while(|a| !a.starts_with("--")).collect()
    }

    #[test]
    fn each_flag_once_with_everything_in_it() {
        let o = Options {
            cwd: "/w/shop".into(),
            resume: Some("s".into()),
            resume_at: Some("m".into()),
            model: "sonnet".into(),
            protect_secrets: true,
            tickets: true,
            memory: true,
            radar: true,
            deepseek: true,
            codegraph: true,
            codetrust: true,
            no_code_delegation: true,
            library: Some(json!({"command": "python"})),
            ..Options::default()
        };
        let args = arguments(&o);
        for flag in ["--mcp-config", "--allowedTools", "--disallowedTools", "--settings", "--resume"] {
            assert_eq!(args.iter().filter(|a| *a == flag).count(), 1, "{flag}");
        }
        assert!(args.contains(&"--fork-session".into()) && !args.contains(&"--effort".into()));
        let servers: Value = serde_json::from_str(after(&args, "--mcp-config")[0]).unwrap();
        let names: Vec<_> = servers["mcpServers"].as_object().unwrap().keys().collect();
        assert_eq!(names, ["tickets", "memory", "radar", "deepseek", "codegraph", "codetrust", "library"]);
        assert_eq!(servers["mcpServers"]["tickets"]["env"]["CTUI_PROJECT"], "shop");
        let allowed = after(&args, "--allowedTools");
        // What spends, sends code out, runs the project or changes files always asks.
        for asks in ["radar_search", "delegate_code", "apply_delegation", "codetrust_check"] {
            assert!(!allowed.iter().any(|t| t.contains(asks)), "{asks}");
        }
        let denied = after(&args, "--disallowedTools");
        assert!(["Read(**/.env)", "Agent", "mcp__deepseek__delegate_code"].iter().all(|t| denied.contains(t)));
    }

    #[test]
    fn a_plain_session_brings_no_servers() {
        let args = arguments(&Options { agents: true, team: Some(json!({})), chat: true, ..Options::default() });
        assert!(
            !["--mcp-config", "--allowedTools", "--disallowedTools", "--agents"]
                .iter()
                .any(|f| args.contains(&f.to_string()))
        );
        assert_eq!(after(&args, "--tools"), [""]);
        assert!(
            arguments(&Options { agents: true, team: Some(json!({})), ..Options::default() })
                .contains(&"--agents".into())
        );
    }

    #[test]
    fn what_goes_to_claude() {
        let send = |text: &str, images: Vec<Image>| {
            let content = UserContent { text: text.into(), images };
            message(ToSession::Send { content, uuid: "u".into() }).unwrap()["message"]["content"].clone()
        };
        assert_eq!(send("hi", vec![]), "hi");
        let picture = || vec![Image { mime: "image/png".into(), data: "AA".into() }];
        assert_eq!(send(" ", picture()).as_array().unwrap().len(), 1);
        assert_eq!(send("see", picture())[1]["text"], "see");
        let deny = Decision::Deny { message: "no".into() };
        let answer = message(ToSession::Respond { request_id: "r".into(), decision: deny }).unwrap();
        assert_eq!(answer["response"]["response"], json!({"behavior": "deny", "message": "no"}));
    }

    #[tokio::test]
    async fn a_process_from_start_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("claude");
        let script = "#!/bin/sh\nread -r line\necho '{\"type\":\"system\",\"subtype\":\"thinking_tokens\"}'\ncase $line in *stay*) sleep 30;; esac\necho broken >&2\nexit 2\n";
        std::fs::write(&fake, script).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let begin = |text: &str| {
            let (tx, events) = mpsc::unbounded_channel();
            let options = Options { cwd: dir.path().into(), ..Options::default() };
            let session = start_as(&fake.to_string_lossy(), options, move |e| drop(tx.send(e)));
            let content = UserContent { text: text.into(), images: vec![] };
            session.tell(ToSession::Send { content, uuid: "u".into() });
            (session, events)
        };
        let (session, mut events) = begin("go");
        assert_eq!(events.recv().await, Some(SessionEvent::Thinking));
        assert_eq!(events.recv().await, Some(SessionEvent::Exit { error: Some("broken".into()) }));
        assert!(!session.running());
        let (session, mut events) = begin("stay");
        assert_eq!(events.recv().await, Some(SessionEvent::Thinking));
        session.tell(ToSession::Stop);
        session.ended().await;
        assert_eq!(events.recv().await, None, "one that is stopped says nothing");
    }
}
