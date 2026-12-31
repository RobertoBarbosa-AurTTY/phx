//! What a conversation is made of. Serialized, these are the shapes the window and the terminal draw (`ui/src/lib/engine.ts`).
use crate::always_ask::Danger;
use crate::session::{AgentEnd, Image, Input, McpServer};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Who answered, when it was not Claude.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Grok,
    Deepseek,
}

impl Agent {
    pub fn name(self) -> &'static str {
        match self {
            Self::Grok => "grok",
            Self::Deepseek => "deepseek",
        }
    }
}

/// A reply aimed at one earlier message, the way a messenger quotes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    /// Empty when the quote was read back from a session file.
    pub block_id: String,
    pub author: String,
    /// What the model sees, so it knows which message the question is about.
    pub excerpt: String,
}

/// A picture sent in a message; the chat keeps only its id.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub id: String,
    pub image: Image,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Queued {
    pub text: String,
    pub images: Vec<Picture>,
    pub reply: Option<Quote>,
    pub aside: bool,
    /// What the bubble shows when it is not `text` (long pastes folded to a marker).
    pub display: Option<String>,
    /// Given to the model during a turn, with this uuid, and not taken in yet.
    pub sent: Option<String>,
    /// Sent, and the user asked to remove it: it goes when the program confirms.
    pub dropped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolStatus {
    Running,
    Ok,
    Error,
    Denied,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub file: String,
    pub start_line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    pub removed: Vec<String>,
    pub added: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    pub hidden: usize,
}

/// A file around an edit, so that the edit can be undone.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub path: PathBuf,
    pub before: FileContent,
    /// Set once the tool succeeded.
    pub after: Option<FileContent>,
}

/// `None`: there was no file.
pub type FileContent = Option<Vec<u8>>;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserBlock {
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<Quote>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub aside: bool,
    /// There when the prompt can be edited and sent again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
}

/// How a message begins that phx sent by itself, after checking a work, as the chat shows it.
pub const SENT_BACK: &str = "↩ phx sent the work back";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TextBlock {
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<Agent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolBlock {
    pub id: String,
    pub name: String,
    pub input: Input,
    pub status: ToolStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(skip)]
    pub started_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<Diff>,
    #[serde(skip)]
    pub snapshot: Option<Snapshot>,
    pub undone: bool,
    /// Who let it run, or not, in the place of the user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judged: Option<Box<Judged>>,
}

/// What the reviewer answered to a request of an agent.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Judged {
    pub by: String,
    pub allowed: bool,
    pub why: String,
}

impl ToolBlock {
    /// The file can still be put back as it was before this edit.
    pub fn undoable(&self) -> bool {
        self.status == ToolStatus::Ok && !self.undone && self.snapshot.as_ref().is_some_and(|s| s.after.is_some())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellBlock {
    pub id: String,
    pub command: String,
    pub output: String,
    pub exit_code: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Info,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NoticeBlock {
    pub id: String,
    pub text: String,
    pub tone: Tone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Pending,
    Running,
    Ok,
    Fail,
    Skipped,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FlowStep {
    pub text: String,
    pub shell: bool,
    pub status: StepStatus,
    /// The end of what a shell step printed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FlowState {
    Ask,
    Running,
    Done,
    Failed,
    Skipped,
}

/// A flow in the chat: it asks first, then shows each step.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FlowBlock {
    pub id: String,
    pub name: String,
    /// What fired it: "ticket #3 done", "manual".
    pub reason: String,
    /// Number and title.
    #[serde(skip)]
    pub ticket: Option<(u32, String)>,
    pub state: FlowState,
    pub steps: Vec<FlowStep>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AgentLog {
    pub at: i64,
    pub text: String,
}

/// An agent the model started.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRun {
    pub id: String,
    pub name: String,
    pub task: String,
    pub status: RunStatus,
    /// It goes on after the turn that started it ends.
    pub background: bool,
    pub started_at: i64,
    /// Its last sign of life.
    pub last_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
    pub actions: u64,
    pub log: Vec<AgentLog>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RunStatus {
    Running,
    #[serde(untagged)]
    Ended(AgentEnd),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TeamBlock {
    pub id: String,
    pub agents: Vec<AgentRun>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeliveryState {
    #[default]
    Checking,
    /// The commands of the project need the user's leave.
    Ask,
    /// It went back to the model.
    Back,
    Done,
    /// It went back as often as it may, and is not finished.
    Failed,
    /// The model needs something only the user can give.
    Waiting,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Ok,
    Warn,
    Fail,
    Unknown,
    /// Only a suggestion.
    Note,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeliveryLine {
    pub mark: Mark,
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

/// The check of a piece of work the model says it finished.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DeliveryBlock {
    pub id: String,
    /// From 1.
    pub round: u32,
    pub state: DeliveryState,
    pub title: String,
    /// It ended, and not everything could be verified.
    pub unsure: bool,
    /// The commands it asks leave for.
    pub commands: Vec<String>,
    pub lines: Vec<DeliveryLine>,
    /// Its id in CodeTrust.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    User(UserBlock),
    Text(TextBlock),
    Tool(ToolBlock),
    Shell(ShellBlock),
    Notice(NoticeBlock),
    Flow(FlowBlock),
    Team(TeamBlock),
    Delivery(DeliveryBlock),
}

impl Block {
    pub fn id(&self) -> &str {
        match self {
            Self::User(b) => &b.id,
            Self::Text(b) => &b.id,
            Self::Tool(b) => &b.id,
            Self::Shell(b) => &b.id,
            Self::Notice(b) => &b.id,
            Self::Flow(b) => &b.id,
            Self::Team(b) => &b.id,
            Self::Delivery(b) => &b.id,
        }
    }
}

/// Shared with the front-ends: a block that did not change is the same pointer, which is how a patch knows what to send.
pub type Blocks = Vec<Arc<Block>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Permission {
    pub request_id: String,
    pub tool: String,
    pub tool_id: String,
    pub input: Input,
    pub description: Option<String>,
    /// Asked every time, whatever was allowed before.
    pub danger: Option<Danger>,
    /// The reviewer is about to answer it; the user still may.
    pub judging: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    #[default]
    Pending,
    InProgress,
    Completed,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Task {
    #[serde(skip)]
    pub id: Option<String>,
    pub content: String,
    pub status: TaskStatus,
    /// The numbers of those that must be completed before it.
    #[serde(skip)]
    pub needs: Vec<String>,
    /// Who does it, when it was said.
    #[serde(skip)]
    pub owner: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Agent,
    Chat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

/// One message of a saved conversation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub role: Role,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
}

/// What a saved session had used.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SavedUsage {
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cache_read: u64,
    pub context_used: u64,
    pub context_window: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: String,
    pub cwd: PathBuf,
    pub name: String,
    pub session_id: Option<String>,
    pub blocks: Blocks,
    pub busy: bool,
    pub thinking: bool,
    pub permission: Option<Permission>,
    /// Asked while another request was on screen: each one must be answered, or the turn hangs.
    pub waiting: Vec<Permission>,
    pub queue: Vec<Queued>,
    /// The user stopped the turn: the queue waits instead of going out by itself.
    pub held: bool,
    /// The next session resumes only up to this message (an edited prompt).
    pub rewind_to: Option<String>,
    /// Notes that go with the next message.
    pub pending_context: Vec<String>,
    /// The name the session reported.
    pub model: Option<String>,
    /// The model picked for this tab.
    pub picked: Option<String>,
    pub mcp: Vec<McpServer>,
    pub commands: Vec<String>,
    pub context_files: Vec<String>,
    pub tasks: Vec<Task>,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cache_read: u64,
    /// USD this conversation spent on DeepSeek, estimated. Claude is a plan and is not counted.
    pub cost_usd: Option<f64>,
    pub context_used: u64,
    pub context_window: u64,
    /// The last block already folded into a fresh session, and the brief that session began with.
    pub folded_at: Option<String>,
    pub folded_brief: Option<String>,
    pub branch: Option<String>,
    pub mode: Mode,
    pub always_allow: Vec<String>,
    /// Finished, or needs the user, while they looked elsewhere.
    pub unread: bool,
}

/// `b12`, `tab3`: unique while phx runs.
pub fn next_id(prefix: &str) -> String {
    static LAST: AtomicU64 = AtomicU64::new(0);
    format!("{prefix}{}", LAST.fetch_add(1, Ordering::Relaxed) + 1)
}
