//! The language between a model's program (Claude Code, Grok) and the engine: what goes in, what comes out.
//! `phx-engine` speaks stream-json and `phx-models` speaks ACP; both end up here, so the rest never knows which one runs.
use crate::state::Task;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use tokio::sync::{mpsc, watch};

pub type Input = Map<String, Value>;

/// Tokens of one model in one turn, as Claude Code names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelTokens {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
}

/// How much of a plan is used: fractions (0–1), and when each window resets (epoch seconds).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlanLimits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub week: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_resets: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub week_resets: Option<i64>,
    /// When it was read, epoch milliseconds.
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpServer {
    pub name: String,
    pub status: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentEnd {
    Ok,
    Error,
    Stopped,
}

/// A part of an assistant message; what phx does not show (thinking) is left out by the parser.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Text(String),
    ToolUse { id: String, name: String, input: Input },
}

#[derive(Clone, Debug, PartialEq)]
pub enum SessionEvent {
    Init {
        session_id: String,
        model: String,
        mcp: Vec<McpServer>,
        commands: Vec<String>,
        /// The agents it may start.
        agents: Vec<String>,
    },
    Thinking,
    MessageStart {
        context_tokens: u64,
    },
    Usage(Usage),
    TextStart {
        key: String,
    },
    TextDelta {
        key: String,
        text: String,
    },
    ToolStart {
        id: String,
        name: String,
    },
    /// `streamed`: its text already came as deltas.
    Assistant {
        content: Vec<Content>,
        streamed: bool,
    },
    ToolResult {
        id: String,
        text: String,
        is_error: bool,
    },
    Permission {
        request_id: String,
        tool: String,
        tool_id: String,
        input: Input,
        description: Option<String>,
    },
    Result {
        session_id: String,
        is_error: bool,
        text: Option<String>,
        usage: Usage,
        context_window: Option<u64>,
        /// This turn only, by model, subagents included; empty when the program does not say.
        turn_tokens: BTreeMap<String, ModelTokens>,
    },
    AgentStarted {
        id: String,
        name: String,
        task: String,
        background: bool,
    },
    AgentProgress {
        id: String,
        doing: String,
        actions: u64,
        /// Spent so far; none when the program does not say.
        tokens: Option<u64>,
    },
    AgentBackground {
        id: String,
    },
    AgentEnded {
        id: String,
        status: AgentEnd,
        report: Option<String>,
        /// Its last context and all it wrote.
        tokens: Option<u64>,
    },
    /// A message sent during a turn was taken in; `id` is the uuid it went with.
    Delivered {
        id: String,
    },
    /// Asked to drop a message not yet taken in: `ok` when it was still waiting.
    Cancelled {
        id: String,
        ok: bool,
    },
    /// The whole list of tasks, from a program that tells it by itself.
    Tasks(Vec<Task>),
    /// Tokens the live context holds now.
    Context {
        tokens: u64,
    },
    Limits(PlanLimits),
    /// Percentages read from a `/usage` report: they update the ones shown.
    LimitsReport(PlanLimits),
    /// The process ended by itself. One we stopped says nothing.
    Exit {
        error: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub mime: String,
    /// base64
    pub data: String,
}

/// A message to the model: its text (may be empty when there are images) and its images.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserContent {
    pub text: String,
    pub images: Vec<Image>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    Allow { input: Input },
    Deny { message: String },
}

#[derive(Clone, Debug)]
pub enum ToSession {
    Send {
        content: UserContent,
        uuid: String,
    },
    /// Take back a message not yet taken in.
    Cancel {
        uuid: String,
    },
    Respond {
        request_id: String,
        decision: Decision,
    },
    Interrupt,
    /// One agent; the turn and the others go on.
    StopAgent {
        id: String,
    },
    Stop,
}

/// A running program. The task that owns the process holds the other ends: it reads `ToSession`, writes events to the
/// channel it was given, and drops the `watch` sender when the process is really gone.
#[derive(Clone, Debug)]
pub struct Session {
    pub tx: mpsc::UnboundedSender<ToSession>,
    pub gone: watch::Receiver<()>,
}

impl Session {
    /// False once the process ended or was stopped.
    pub fn running(&self) -> bool {
        !self.tx.is_closed()
    }

    pub fn tell(&self, what: ToSession) {
        // A session that just ended says so with `Exit`; nothing to do here.
        let _ = self.tx.send(what);
    }

    /// Resolves when the process has ended, so its files can be touched.
    pub async fn ended(mut self) {
        while self.gone.changed().await.is_ok() {}
    }
}
