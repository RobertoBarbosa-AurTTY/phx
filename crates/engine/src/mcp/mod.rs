//! phx's own MCP servers. They are this same program, started by Claude Code as `phx mcp <name>`: JSON-RPC in lines, tools only.
mod codegraph;
mod codetrust;
mod deepseek;
mod memory;
mod radar;
mod tickets;

use anyhow::bail;
use phx_base::paths;
use phx_domain::session::Input;
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Mutex;
use tokio::task::JoinSet;

/// `phx mcp <name>`: serves until its input closes.
pub fn main(name: &str) -> ExitCode {
    let Some(server) = Server::parse(name) else {
        eprintln!("phx has no MCP server called {name}");
        return ExitCode::FAILURE;
    };
    let served = tokio::runtime::Runtime::new().and_then(|runtime| runtime.block_on(server.serve()));
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("phx mcp {name}: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Server {
    Tickets,
    Memory,
    Radar,
    Deepseek,
    Codegraph,
    Codetrust,
}

impl Server {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tickets => "tickets",
            Self::Memory => "memory",
            Self::Radar => "radar",
            Self::Deepseek => "deepseek",
            Self::Codegraph => "codegraph",
            Self::Codetrust => "codetrust",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Tickets, Self::Memory, Self::Radar, Self::Deepseek, Self::Codegraph, Self::Codetrust]
            .into_iter()
            .find(|s| s.name() == name)
    }

    /// The tools that need no permission. What spends money, sends code out, runs the project or changes files is never here.
    pub fn allowed(self) -> &'static [&'static str] {
        match self {
            Self::Tickets => &["ticket_open", "ticket_status", "ticket_list"],
            Self::Memory => &["memory_save", "memory_read", "rule_save", "rule_forget"],
            Self::Radar | Self::Codetrust => &[],
            Self::Deepseek => &["summarize_document", "extract", "discard_delegation"],
            Self::Codegraph => &codegraph::TOOLS,
        }
    }

    /// Its entry in `--mcp-config`.
    pub fn config(self, cwd: &Path) -> Value {
        let env = match self {
            Self::Tickets => {
                json!({"CTUI_PROJECT": paths::base_name(cwd), "CTUI_TICKETS": phx_domain::tickets::folder()})
            }
            Self::Memory => json!({"CTUI_PROJECT_DIR": cwd, "CTUI_MEMORY": phx_domain::memory::root()}),
            Self::Codegraph | Self::Codetrust => json!({"CTUI_PROJECT_DIR": cwd}),
            Self::Radar | Self::Deepseek => json!({}),
        };
        json!({"command": paths::program(), "args": ["mcp", self.name()], "env": env})
    }

    fn tools(self) -> Value {
        match self {
            Self::Tickets => tickets::tools(),
            Self::Memory => memory::tools(),
            Self::Radar => radar::tools(),
            Self::Deepseek => deepseek::tools(),
            Self::Codegraph => codegraph::tools(),
            Self::Codetrust => codetrust::tools(),
        }
    }

    async fn call(self, tool: &str, args: &Input) -> anyhow::Result<String> {
        match self {
            Self::Tickets => tickets::call(tool, args).await,
            Self::Memory => memory::call(tool, args),
            Self::Radar => radar::call(tool, args).await,
            Self::Deepseek => deepseek::call(tool, args).await,
            Self::Codegraph => codegraph::call(tool, args).await,
            Self::Codetrust => codetrust::call(tool, args).await,
        }
    }

    /// Until its input closes.
    pub async fn serve(self) -> std::io::Result<()> {
        self.talk(tokio::io::BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await
    }

    async fn talk(
        self,
        input: impl AsyncBufRead + Unpin,
        out: impl AsyncWrite + Unpin + Send + 'static,
    ) -> std::io::Result<()> {
        let out = Arc::new(Mutex::new(out));
        let mut lines = input.lines();
        let mut calls = JoinSet::new();
        while let Some(line) = lines.next_line().await? {
            let Ok(request) = serde_json::from_str::<Value>(&line) else { continue };
            let out = out.clone();
            // Apart: a call may take minutes, and the others do not wait for it.
            calls.spawn(async move {
                if let Some(answer) = self.answer(&request).await {
                    let mut out = out.lock().await;
                    // Whoever asked may be gone.
                    let _ = out.write_all(format!("{answer}\n").as_bytes()).await;
                    let _ = out.flush().await;
                }
            });
        }
        calls.join_all().await;
        Ok(())
    }

    /// `None` for a notification, which has no id.
    async fn answer(self, request: &Value) -> Option<Value> {
        let id = request.get("id")?;
        let params = &request["params"];
        let method = request["method"].as_str().unwrap_or_default();
        let result = match method {
            "initialize" => json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": self.name(), "version": env!("CARGO_PKG_VERSION")},
            }),
            "ping" => json!({}),
            "tools/list" => json!({"tools": self.tools()}),
            "tools/call" => {
                let args = params["arguments"].as_object().cloned().unwrap_or_default();
                let called = self.call(params["name"].as_str().unwrap_or_default(), &args).await;
                let is_error = called.is_err();
                let text = called.unwrap_or_else(|e| format!("{e:#}"));
                json!({"content": [{"type": "text", "text": text}], "isError": is_error})
            }
            other => {
                let error = json!({"code": -32601, "message": format!("method not supported: {other}")});
                return Some(json!({"jsonrpc": "2.0", "id": id, "error": error}));
            }
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }
}

fn text<'a>(args: &'a Input, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or_default().trim()
}

fn required<'a>(args: &'a Input, key: &str) -> anyhow::Result<&'a str> {
    match text(args, key) {
        "" => bail!("{key} is required"),
        value => Ok(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_protocol() {
        let requests = [
            json!({"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
            json!({"method": "notifications/initialized"}),
            json!({"id": 2, "method": "nope"}),
            json!({"id": 3, "method": "tools/call", "params": {"name": "radar_search", "arguments": {"topic": " "}}}),
        ];
        let input = requests.map(|r| r.to_string()).join("\n") + "\nnoise\n";
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        Server::Radar.talk(input.as_bytes(), theirs).await.unwrap();
        let mut lines = tokio::io::BufReader::new(ours).lines();
        let mut answers = vec![];
        while let Some(line) = lines.next_line().await.unwrap() {
            answers.push(serde_json::from_str::<Value>(&line).unwrap());
        }
        answers.sort_by_key(|a| a["id"].as_u64());
        assert_eq!(answers.len(), 3, "a notification has no answer");
        assert_eq!(answers[0]["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(answers[1]["error"]["code"], -32601);
        assert_eq!(
            answers[2]["result"],
            json!({"content": [{"type": "text", "text": "topic is required"}], "isError": true})
        );
    }

    #[test]
    fn what_is_allowed_exists() {
        for server in
            [Server::Tickets, Server::Memory, Server::Radar, Server::Deepseek, Server::Codegraph, Server::Codetrust]
        {
            assert_eq!(Server::parse(server.name()), Some(server));
            let tools = server.tools();
            let names: Vec<_> = tools.as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
            assert!(!names.is_empty() && server.allowed().iter().all(|t| names.contains(t)), "{names:?}");
        }
    }
}
