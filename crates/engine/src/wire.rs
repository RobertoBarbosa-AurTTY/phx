//! What the engine tells a front-end, and what a front-end asks of it. The window (`ui/src/lib/engine.ts`) and the terminal
//! draw only this. Each one gets just the parts that changed.
use crate::logs::Level;
use phx_domain::session::{Image, Input, McpServer, PlanLimits};
use phx_domain::state::{Block, Blocks, Diff, Mode, Task};
use phx_domain::tickets::Status;
use phx_models::choices::Group;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TabHead {
    pub id: String,
    pub name: String,
    pub cwd: String,
    pub busy: bool,
    pub unread: bool,
    pub asking: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AgentName {
    /// Empty: the default one.
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeepseekInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
    pub peak: bool,
    /// When the peak, or what is not it, ends.
    pub until: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeInfo {
    pub used: u32,
    pub limit: u32,
    pub warn_at: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ModelInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub group: Group,
    pub detail: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AppInfo {
    pub version: &'static str,
    pub tabs: Vec<TabHead>,
    pub active: usize,
    pub theme: String,
    pub effort: String,
    pub agent: AgentName,
    pub details: bool,
    pub redact: bool,
    pub tickets: bool,
    /// Of the plan of the model in use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limits: Option<PlanLimits>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deepseek: Option<DeepseekInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free: Option<FreeInfo>,
    /// DeepClaude hands work to DeepSeek now.
    pub economy: bool,
    pub models: Vec<ModelInfo>,
    /// Grows at each thing an agent does: the AgentOps tab reads again when it changes.
    #[serde(rename = "agentEvents")]
    pub agent_events: u64,
    /// A newer version is out: the bar offers it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asking {
    pub request_id: String,
    pub tool_name: String,
    /// Its block in the chat.
    pub tool_id: String,
    pub input: Input,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub editable: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<Diff>,
    /// Why "always allow" does not cover it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub danger: Option<&'static str>,
    /// The reviewer is about to answer it.
    pub judging: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Waiting {
    pub text: String,
    pub aside: bool,
    /// It can go back to the box without losing a picture or a quote.
    pub editable: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TabInfo {
    pub id: String,
    pub cwd: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub busy: bool,
    pub thinking: bool,
    pub mode: Mode,
    pub model: String,
    pub model_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission: Option<Asking>,
    pub queue: Vec<Waiting>,
    /// You stopped the turn: the queue waits for you.
    pub held: bool,
    pub tasks: Vec<Task>,
    pub context_used: u64,
    pub context_window: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cache_read: u64,
    /// When the answer being written was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    pub files: Vec<String>,
    pub mcp: Vec<McpServer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TicketRow {
    pub id: u32,
    pub title: String,
    pub status: Status,
    pub scope: String,
    pub result: String,
    pub opened: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StepRow {
    pub text: String,
    pub shell: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FlowRow {
    pub name: String,
    pub description: String,
    pub trigger: &'static str,
    pub steps: Vec<StepRow>,
    pub body: String,
    pub path: String,
    /// It can be run by hand.
    pub runs: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NoteRow {
    pub title: String,
    /// `17/12 14:05`.
    pub changed: String,
}

/// What is open over the chat.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Overlay {
    Prompt {
        /// What it is about, in a word or two.
        name: &'static str,
        title: String,
        secret: bool,
        value: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    File {
        label: String,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        note: bool,
        busy: bool,
        can_restore: bool,
        /// Its name, description and effort get fields.
        agent: bool,
    },
    Models,
    Agents,
    Tickets {
        all: bool,
    },
    Flows {
        list: Vec<FlowRow>,
    },
    Notes {
        list: Vec<NoteRow>,
    },
    Usage {
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    Report {
        title: String,
        /// Still being read when there is none.
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LogLine {
    pub id: u64,
    pub text: String,
    pub level: Level,
    /// The lines of one entry (a message and its stack trace) share it.
    pub entry: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Score {
    pub pass: u32,
    pub fail: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LogsInfo {
    pub spec: String,
    pub live: bool,
    pub tests: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<Score>,
    /// The lines before this one are gone.
    pub first: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Command {
    pub name: String,
    pub description: String,
}

/// A block as a front-end gets it: long texts cut, and whether its edit can still be undone.
#[derive(Clone, Debug)]
pub struct WireBlock(pub Arc<Block>);

const LONG: usize = 20_000;

fn cut(text: &mut String, max: usize) {
    if let Some((at, _)) = text.char_indices().nth(max) {
        let more = text[at..].chars().count();
        text.truncate(at);
        text.push_str(&format!("\n… ({more} more characters)"));
    }
}

fn cut_input(input: &Input) -> Input {
    let mut input = input.clone();
    for value in input.values_mut() {
        if let Value::String(text) = value {
            cut(text, LONG);
        }
    }
    input
}

impl Serialize for WireBlock {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match &*self.0 {
            Block::Tool(tool) => {
                #[derive(Serialize)]
                struct Tool<'a> {
                    #[serde(flatten)]
                    block: &'a Block,
                    undoable: bool,
                }
                let mut shown = tool.clone();
                shown.input = cut_input(&tool.input);
                shown.result.iter_mut().for_each(|r| cut(r, LONG));
                let undoable = tool.undoable();
                Tool { block: &Block::Tool(shown), undoable }.serialize(to)
            }
            Block::Shell(shell) => {
                let mut shown = shell.clone();
                cut(&mut shown.output, LONG);
                Block::Shell(shown).serialize(to)
            }
            other => other.serialize(to),
        }
    }
}

/// `set` replaces or adds by position, `add` goes at the end of the text already there, `length` cuts the rest.
#[derive(Clone, Debug, Serialize)]
pub struct BlocksPatch {
    pub tab: String,
    pub length: usize,
    pub set: Vec<(usize, WireBlock)>,
    pub add: Vec<(usize, String)>,
}

/// Each part comes only when it changed; an inner `None` means it is gone.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<AppInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<TabInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tickets: Option<Vec<TicketRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay: Option<Option<Overlay>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<Command>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logs: Option<Option<LogsInfo>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub log_lines: Vec<LogLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<BlocksPatch>,
}

/// Everything a front-end shows, as of now.
#[derive(Clone, Debug)]
pub struct View {
    pub app: AppInfo,
    pub tab: TabInfo,
    pub tickets: Vec<TicketRow>,
    pub overlay: Option<Overlay>,
    pub commands: Vec<Command>,
    pub logs: Option<LogsInfo>,
    pub lines: Vec<LogLine>,
    pub blocks: Blocks,
}

fn changed<T: Clone + PartialEq>(old: Option<&T>, new: &T) -> Option<T> {
    (old != Some(new)).then(|| new.clone())
}

impl View {
    /// What a front-end that has `old` needs to have this one; `None` when nothing changed.
    pub fn since(&self, old: Option<&View>) -> Option<Patch> {
        let line = old.and_then(|o| o.lines.last()).map_or(0, |l| l.id);
        let restarted = self.lines.last().is_some_and(|l| l.id < line);
        let patch = Patch {
            app: changed(old.map(|o| &o.app), &self.app),
            tab: changed(old.map(|o| &o.tab), &self.tab),
            tickets: changed(old.map(|o| &o.tickets), &self.tickets),
            overlay: changed(old.map(|o| &o.overlay), &self.overlay),
            commands: changed(old.map(|o| &o.commands), &self.commands),
            logs: changed(old.map(|o| &o.logs), &self.logs),
            log_lines: self.lines.iter().filter(|l| restarted || l.id > line).cloned().collect(),
            blocks: self.blocks_since(old),
        };
        let Patch { app, tab, tickets, overlay, commands, logs, log_lines, blocks } = &patch;
        let nothing = app.is_none()
            && tab.is_none()
            && tickets.is_none()
            && overlay.is_none()
            && commands.is_none()
            && logs.is_none()
            && log_lines.is_empty()
            && blocks.is_none();
        (!nothing).then_some(patch)
    }

    fn blocks_since(&self, old: Option<&View>) -> Option<BlocksPatch> {
        let same = old.filter(|o| o.tab.id == self.tab.id);
        let before = same.map_or(&[][..], |o| &o.blocks);
        let (mut set, mut add) = (vec![], vec![]);
        for (i, now) in self.blocks.iter().enumerate() {
            match before.get(i) {
                Some(was) if Arc::ptr_eq(was, now) => {}
                Some(was) => match grown(was, now) {
                    Some(more) => add.push((i, more.to_string())),
                    None => set.push((i, WireBlock(now.clone()))),
                },
                None => set.push((i, WireBlock(now.clone()))),
            }
        }
        let quiet = same.is_some() && set.is_empty() && add.is_empty() && before.len() == self.blocks.len();
        (!quiet).then(|| BlocksPatch { tab: self.tab.id.clone(), length: self.blocks.len(), set, add })
    }
}

/// What was added at the end of a text, when that is all that changed.
fn grown<'a>(was: &Block, now: &'a Block) -> Option<&'a str> {
    match (was, now) {
        (Block::Text(a), Block::Text(b)) if a.id == b.id => {
            b.text.strip_prefix(a.text.as_str()).filter(|m| !m.is_empty())
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    Allow,
    Always,
    Deny,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TicketTo {
    Done,
    Cancelled,
    Open,
    Edit,
    New,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileDo {
    Save,
    Close,
    Fix,
    Restore,
}

/// What a front-end may ask. `tab` guards against acting on one that is no longer in use.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Ask {
    Submit {
        tab: String,
        text: String,
        #[serde(default)]
        images: Vec<Image>,
        reply_to: Option<String>,
        #[serde(default)]
        aside: bool,
        /// The sent prompt this one takes the place of.
        edit_of: Option<String>,
        /// What the chat shows instead of `text` (a long paste folded to a marker).
        display: Option<String>,
    },
    Resume {
        tab: String,
    },
    Interrupt {
        tab: String,
    },
    /// One agent, of any tab.
    StopAgent {
        id: String,
    },
    /// Agents that were cut short, of one conversation, go on.
    ResumeAgents {
        ids: Vec<String>,
    },
    /// They are not to go on: phx forgets them.
    DropAgents {
        ids: Vec<String>,
    },
    Permit {
        tab: String,
        request_id: String,
        choice: Choice,
        edited: Option<String>,
        answers: Option<BTreeMap<String, String>>,
    },
    Unqueue {
        tab: String,
        index: usize,
    },
    /// The user's version of code in the chat: block `n` of an answer or, without `n`, an edit that already ran.
    Rewrite {
        tab: String,
        id: String,
        n: Option<usize>,
        text: String,
    },
    /// A button: `tab:2`, `undo:b7`, `flow:run:b9`…
    Action {
        id: String,
    },
    /// A saved conversation, of any folder.
    Open {
        id: String,
    },
    Agent {
        id: String,
    },
    Model {
        index: usize,
    },
    Effort {
        level: String,
    },
    Theme {
        name: String,
    },
    Ticket {
        id: u32,
        to: TicketTo,
    },
    /// To the question that is open.
    Answer {
        text: String,
    },
    File {
        what: FileDo,
        text: String,
    },
    /// Opens a note; -1 makes a new one.
    Note {
        index: i64,
    },
    Close,
    Investigate {
        line: u64,
    },
    Focus {
        client: String,
        on: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use phx_domain::state::{ShellBlock, TextBlock};

    #[test]
    fn asks_as_the_window_writes_them() {
        let ask = |v: Value| serde_json::from_value::<Ask>(v).unwrap();
        let submit = ask(serde_json::json!({"do": "submit", "tab": "t", "text": "hi", "editOf": "b1",
            "images": [{"mime": "image/png", "data": "", "width": 1, "height": 1}]}));
        assert!(matches!(submit, Ask::Submit { edit_of: Some(_), images, .. } if images.len() == 1));
        assert_eq!(ask(serde_json::json!({"do": "close"})), Ask::Close);
        assert!(matches!(ask(serde_json::json!({"do": "note", "index": -1})), Ask::Note { index: -1 }));
        assert!(serde_json::from_value::<Ask>(serde_json::json!({"do": "rm"})).is_err());
    }

    #[test]
    fn a_growing_text_sends_only_what_it_gained() {
        let text =
            |t: &str| Block::Text(TextBlock { id: "a".into(), text: t.into(), at: None, agent: None, model: None });
        assert_eq!(grown(&text("ab"), &text("abc")), Some("c"));
        assert_eq!(grown(&text("ab"), &text("xb")), None);
    }

    #[test]
    fn long_outputs_are_cut() {
        let block = ShellBlock { id: "s".into(), command: "c".into(), output: "é".repeat(LONG + 5), exit_code: 0 };
        let shown = serde_json::to_value(WireBlock(Arc::new(Block::Shell(block)))).unwrap();
        assert!(shown["output"].as_str().unwrap().ends_with("é\n… (5 more characters)"));
        assert_eq!((&shown["kind"], &shown["exitCode"]), (&"shell".into(), &0.into()));
    }
}
