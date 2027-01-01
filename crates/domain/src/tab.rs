//! How a conversation changes: what the user does to it, and what its program reports.
use crate::always_ask::Danger;
use crate::aside::without_asides;
use crate::model;
use crate::session::{Content, Input, SessionEvent};
use crate::state::*;
use phx_base::{format::now_ms, paths, text};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What was read from disk for an event: the conversation itself opens no file.
#[derive(Debug, Default)]
pub struct Gathered {
    pub danger: Option<Danger>,
    pub diffs: HashMap<String, Diff>,
    pub snapshots: HashMap<String, Snapshot>,
    pub after: HashMap<String, FileContent>,
}

/// What the conversation says where the user stopped an answer.
pub const STOPPED: &str = "you stopped the answer here: what was done stays, and a new message goes on from it";

/// A message as it goes to the screen.
#[derive(Debug, Default)]
pub struct Sent {
    pub text: String,
    pub images: Vec<String>,
    pub reply: Option<Quote>,
    pub aside: bool,
    pub uuid: Option<String>,
}

impl Tab {
    pub fn new(cwd: PathBuf, picked: Option<String>) -> Self {
        Self {
            id: next_id("tab"),
            name: paths::base_name(&cwd),
            cwd,
            session_id: None,
            blocks: vec![],
            busy: false,
            thinking: false,
            permission: None,
            waiting: vec![],
            queue: vec![],
            held: false,
            rewind_to: None,
            pending_context: vec![],
            model: None,
            picked,
            mcp: vec![],
            commands: vec![],
            context_files: vec![],
            tasks: vec![],
            tokens_in: 0,
            tokens_out: 0,
            cache_read: 0,
            cost_usd: None,
            context_used: 0,
            context_window: 200_000,
            folded_at: None,
            folded_brief: None,
            branch: None,
            mode: Mode::default(),
            always_allow: vec![],
            unread: false,
        }
    }

    /// The model it talks to. Names of backends that no longer exist fall back to the default.
    pub fn model_name(&self) -> &str {
        self.picked.as_deref().filter(|m| model::is_known(m)).unwrap_or(model::ORCHESTRATOR)
    }

    pub fn push(&mut self, block: Block) {
        self.blocks.push(Arc::new(block));
    }

    pub fn notice(&mut self, text: impl Into<String>, tone: Tone) {
        self.push(Block::Notice(NoticeBlock { id: next_id("b"), text: text.into(), tone }));
    }

    /// Whether the end of the conversation says already that the user stopped it.
    pub fn said_stopped(&self) -> bool {
        let last = self.blocks.iter().rev().take_while(|b| !matches!(&***b, Block::User(_)));
        last.into_iter().any(|b| matches!(&**b, Block::Notice(n) if n.text == STOPPED))
    }

    /// A Markdown message made by phx itself.
    pub fn report(&mut self, text: String) {
        self.push(Block::Text(TextBlock { id: next_id("b"), text, at: Some(now_ms()), agent: None, model: None }));
    }

    // ---- what the user does

    pub fn send(&mut self, sent: Sent) {
        // An aside must not take the notes the next message of the work still needs.
        if !sent.aside {
            self.pending_context.clear();
        }
        let Sent { text, images, reply, aside, uuid } = sent;
        self.push(Block::User(UserBlock { id: next_id("b"), text, at: Some(now_ms()), images, reply, aside, uuid }));
        self.busy = true;
        self.thinking = true;
    }

    /// The next message of the work is going out: every aside leaves, with its answer.
    pub fn drop_asides(&mut self, keep_session: bool, reset_context: bool) {
        let kept = without_asides(&self.blocks);
        if kept.len() == self.blocks.len() {
            return;
        }
        self.blocks = kept;
        self.notice("side questions removed from context", Tone::Info);
        if !keep_session {
            self.session_id = None;
        }
        if reset_context {
            self.context_used = 0;
        }
    }

    pub fn dequeue(&mut self) -> Option<Queued> {
        let first = (!self.queue.is_empty()).then(|| self.queue.remove(0));
        self.held &= !self.queue.is_empty();
        first
    }

    /// The message at `index` was given to the running turn, and the notes went with it.
    pub fn queue_sent(&mut self, index: usize, uuid: String) {
        if let Some(q) = self.queue.get_mut(index) {
            q.sent = Some(uuid);
            self.pending_context.clear();
        }
    }

    /// One already given to the model goes only when the cancel is confirmed.
    pub fn queue_remove(&mut self, index: usize) {
        match self.queue.get_mut(index) {
            Some(q) if q.sent.is_some() => q.dropped = true,
            Some(_) => drop(self.queue.remove(index)),
            None => {}
        }
        self.held &= !self.queue.is_empty();
    }

    pub fn hold(&mut self, on: bool) {
        self.held = on && !self.queue.is_empty();
    }

    /// An edited prompt: it and what followed leave the screen, and the session goes back to `to` (none: a new one).
    pub fn rewind(&mut self, block_id: &str, to: Option<String>) {
        let Some(at) = self.blocks.iter().position(|b| b.id() == block_id) else { return };
        self.blocks.truncate(at);
        if to.is_none() {
            self.session_id = None;
        }
        self.rewind_to = to;
        self.tasks.clear();
    }

    pub fn shell(&mut self, command: String, output: String, exit_code: i32) {
        let end = text::tail(&output, 8000);
        self.pending_context.push(format!("Output of `{command}` (exit code {exit_code}):\n```\n{end}\n```"));
        self.push(Block::Shell(ShellBlock { id: next_id("b"), command, output, exit_code }));
    }

    pub fn new_conversation(&mut self) {
        let Self {
            id,
            cwd,
            branch,
            mode,
            always_allow,
            unread,
            picked,
            model,
            mcp,
            commands,
            context_files,
            context_window,
            ..
        } = std::mem::replace(self, Self::new(PathBuf::new(), None));
        let name = paths::base_name(&cwd);
        let context_files = context_files.into_iter().filter(|f| f == "CLAUDE.md").collect();
        *self = Self {
            id,
            cwd,
            name,
            branch,
            mode,
            always_allow,
            unread,
            picked,
            model,
            mcp,
            commands,
            context_files,
            context_window,
            ..Self::new(PathBuf::new(), None)
        };
    }

    /// Shows a saved session; the next message continues it, with the numbers it had.
    pub fn open_conversation(&mut self, session_id: String, messages: Vec<Said>, usage: Option<SavedUsage>) {
        self.new_conversation();
        self.session_id = Some(session_id);
        for Said { role, text, uuid } in messages {
            let id = next_id("b");
            self.push(match role {
                Role::User => {
                    Block::User(UserBlock { id, text, at: None, images: vec![], reply: None, aside: false, uuid })
                }
                Role::Assistant => Block::Text(TextBlock { id, text, at: None, agent: None, model: None }),
            });
        }
        if let Some(u) = usage {
            (self.tokens_in, self.tokens_out, self.cache_read) = (u.tokens_in, u.tokens_out, u.cache_read);
            self.context_used = u.context_used;
            self.context_window = u.context_window.unwrap_or(self.context_window);
        }
    }

    /// The live session was too big: the next one starts from a short brief, and the chat shows exactly that.
    pub fn roll(&mut self, brief: String, notice: String) {
        self.blocks.clear();
        self.notice(notice, Tone::Info);
        self.session_id = None;
        self.context_used = 0;
        self.folded_at = self.blocks.first().map(|b| b.id().to_string());
        self.folded_brief = Some(brief);
    }

    pub fn permission_done(&mut self, allowed: bool, always: Option<String>) {
        let Some(done) = self.permission.take() else { return };
        self.next_permission();
        self.always_allow.extend(always);
        if !allowed {
            self.change_tool(&done.tool_id, |b| b.status = ToolStatus::Denied);
        }
    }

    pub fn request_mut(&mut self, request_id: &str) -> Option<&mut Permission> {
        self.permission.iter_mut().chain(&mut self.waiting).find(|p| p.request_id == request_id)
    }

    /// The reviewer answered, in any order: requests are judged at the same time.
    pub fn request_judged(&mut self, request_id: &str, judged: Judged) {
        let Some(tool) = self.request_mut(request_id).map(|p| p.tool_id.clone()) else { return };
        if self.permission.as_ref().is_some_and(|p| p.request_id == request_id) {
            self.next_permission();
        } else {
            self.waiting.retain(|p| p.request_id != request_id);
        }
        self.change_tool(&tool, |b| {
            if !judged.allowed {
                b.status = ToolStatus::Denied;
            }
            b.judged = Some(Box::new(judged));
        });
    }

    fn next_permission(&mut self) {
        self.permission = (!self.waiting.is_empty()).then(|| self.waiting.remove(0));
    }

    /// What the old session reported no longer applies; the next one reports its own.
    pub fn pick_model(&mut self, model: Option<String>) {
        self.picked = model;
        self.model = None;
    }

    // ---- blocks

    pub fn tool(&self, id: &str) -> Option<&ToolBlock> {
        self.blocks.iter().rev().find_map(|b| match &**b {
            Block::Tool(t) if t.id == id => Some(t),
            _ => None,
        })
    }

    pub fn change_tool(&mut self, id: &str, change: impl FnOnce(&mut ToolBlock)) {
        let found = self.blocks.iter_mut().rev().find(|b| matches!(&***b, Block::Tool(t) if t.id == id));
        if let Some(Block::Tool(tool)) = found.map(Arc::make_mut) {
            change(tool);
        }
    }

    pub fn change_flow(&mut self, id: &str, change: impl FnOnce(&mut FlowBlock)) {
        let found = self.blocks.iter_mut().rev().find(|b| matches!(&***b, Block::Flow(f) if f.id == id));
        if let Some(Block::Flow(flow)) = found.map(Arc::make_mut) {
            change(flow);
        }
    }

    pub fn change_delivery(&mut self, id: &str, change: impl FnOnce(&mut DeliveryBlock)) {
        let found = self.blocks.iter_mut().rev().find(|b| matches!(&***b, Block::Delivery(d) if d.id == id));
        if let Some(Block::Delivery(delivery)) = found.map(Arc::make_mut) {
            change(delivery);
        }
    }

    fn finish_running_tools(&mut self) {
        for block in &mut self.blocks {
            if matches!(&**block, Block::Tool(t) if t.status == ToolStatus::Running)
                && let Block::Tool(tool) = Arc::make_mut(block)
            {
                tool.status = ToolStatus::Error;
            }
        }
    }

    // ---- what its program reports

    pub fn apply(&mut self, event: SessionEvent, mut gathered: Gathered) {
        match event {
            SessionEvent::Init { session_id, model, mcp, commands, .. } => {
                self.session_id = Some(session_id);
                // A turn starts, also one the program starts by itself (a message taken in late, an agent that ended).
                self.busy = true;
                self.rewind_to = None;
                self.model = Some(model);
                self.mcp = mcp;
                self.commands = commands;
            }
            SessionEvent::Thinking => self.thinking = true,
            SessionEvent::MessageStart { context_tokens } => {
                self.context_used = context_tokens;
                self.thinking = true;
            }
            SessionEvent::TextStart { key } => {
                self.thinking = false;
                self.push_text(key, String::new());
            }
            SessionEvent::TextDelta { key, text } => self.append_text(key, &text),
            SessionEvent::ToolStart { id, name } => {
                if self.tool(&id).is_none() {
                    self.thinking = false;
                    self.push_tool(id, name);
                }
            }
            SessionEvent::Assistant { content, streamed } => {
                for part in content {
                    match part {
                        Content::Text(text) if !streamed && !text.trim().is_empty() => {
                            self.push_text(next_id("b"), text)
                        }
                        Content::Text(_) => {}
                        Content::ToolUse { id, name, input } => {
                            if self.tool(&id).is_none() {
                                self.push_tool(id.clone(), name.clone());
                            }
                            self.track(&name, &input);
                            let (diff, snapshot) = (gathered.diffs.remove(&id), gathered.snapshots.remove(&id));
                            self.change_tool(&id, |b| {
                                b.input = input;
                                b.diff = diff.or(b.diff.take());
                                b.snapshot = snapshot.or(b.snapshot.take());
                            });
                        }
                    }
                }
            }
            SessionEvent::ToolResult { id, text, is_error } => {
                self.number_task(&id, &text);
                let after = gathered.after.remove(&id);
                self.change_tool(&id, |b| {
                    b.status = match b.status {
                        ToolStatus::Denied => ToolStatus::Denied,
                        _ if is_error => ToolStatus::Error,
                        _ => ToolStatus::Ok,
                    };
                    b.result = Some(text);
                    b.duration_ms = Some(now_ms() - b.started_at);
                    if let (Some(snapshot), Some(after)) = (&mut b.snapshot, after) {
                        snapshot.after = Some(after);
                    }
                });
                self.thinking = true;
            }
            SessionEvent::Permission { request_id, tool, tool_id, input, description } => {
                self.thinking = false;
                self.waiting.push(Permission {
                    request_id,
                    tool,
                    tool_id,
                    input,
                    description,
                    danger: gathered.danger,
                    judging: false,
                });
                if self.permission.is_none() {
                    self.next_permission();
                }
            }
            SessionEvent::Usage(u) => {
                self.tokens_in += u.input_tokens + u.cache_read_input_tokens + u.cache_creation_input_tokens;
                self.tokens_out += u.output_tokens;
                self.cache_read += u.cache_read_input_tokens;
            }
            SessionEvent::Result { session_id, is_error, text, context_window, .. } => {
                if let (true, Some(text)) = (is_error, text.filter(|t| !t.is_empty())) {
                    self.notice(text, Tone::Error);
                }
                self.stop_agents(true);
                self.end_turn();
                if !session_id.is_empty() {
                    self.session_id = Some(session_id);
                }
                self.context_window = context_window.unwrap_or(self.context_window);
            }
            SessionEvent::Delivered { id } => {
                let Some(at) = self.queue.iter().position(|q| q.sent.as_deref() == Some(&id)) else { return };
                let q = self.queue.remove(at);
                let images = q.images.into_iter().map(|i| i.id).collect();
                let text = q.display.unwrap_or(q.text);
                let at = Some(now_ms());
                self.push(Block::User(UserBlock {
                    id: next_id("b"),
                    text,
                    at,
                    images,
                    reply: q.reply,
                    aside: false,
                    uuid: None,
                }));
            }
            SessionEvent::Cancelled { id, ok: true } => {
                let mine = |q: &Queued| q.sent.as_deref() == Some(&id);
                self.queue.retain(|q| !(mine(q) && q.dropped));
                for q in self.queue.iter_mut().filter(|q| mine(q)) {
                    q.sent = None;
                }
                self.held &= !self.queue.is_empty();
            }
            SessionEvent::AgentStarted { .. }
            | SessionEvent::AgentProgress { .. }
            | SessionEvent::AgentBackground { .. }
            | SessionEvent::AgentEnded { .. } => self.team_event(event, now_ms()),
            SessionEvent::Tasks(tasks) => self.tasks = tasks,
            SessionEvent::Context { tokens } => self.context_used = tokens,
            // Of the whole app, not of a tab.
            SessionEvent::Cancelled { ok: false, .. } | SessionEvent::Limits(_) | SessionEvent::LimitsReport(_) => {}
            SessionEvent::Exit { error } => {
                self.process_gone();
                if let Some(error) = error {
                    self.notice(error, Tone::Error);
                } else if !self.busy && self.permission.is_none() {
                    return;
                }
                self.end_turn();
            }
        }
    }

    fn end_turn(&mut self) {
        self.finish_running_tools();
        self.busy = false;
        self.thinking = false;
        self.permission = None;
        self.waiting.clear();
    }

    /// Its agents ended with it, and what it had not taken in is just queued again.
    pub fn process_gone(&mut self) {
        self.stop_agents(false);
        self.queue.retain(|q| !q.dropped);
        for q in &mut self.queue {
            q.sent = None;
        }
    }

    fn push_text(&mut self, id: String, text: String) {
        let agent = model::agent_of(self.session_id.as_deref(), self.model.as_deref());
        self.push(Block::Text(TextBlock { id, text, at: Some(now_ms()), agent, model: self.model.clone() }));
    }

    fn append_text(&mut self, key: String, more: &str) {
        let found = self.blocks.iter_mut().rev().find(|b| matches!(&***b, Block::Text(t) if t.id == key));
        match found.map(Arc::make_mut) {
            Some(Block::Text(block)) => block.text.push_str(more),
            _ => self.push_text(key, more.to_string()),
        }
    }

    fn push_tool(&mut self, id: String, name: String) {
        self.push(Block::Tool(ToolBlock {
            id,
            name,
            input: Input::new(),
            status: ToolStatus::Running,
            result: None,
            started_at: now_ms(),
            duration_ms: None,
            diff: None,
            snapshot: None,
            undone: false,
            judged: None,
        }));
    }

    /// The files and tasks at the side, from what a tool was called with.
    fn track(&mut self, name: &str, input: &Input) {
        let str_of = |key: &str| input.get(key).and_then(Value::as_str);
        if let Some(file) = str_of("file_path").or_else(|| str_of("notebook_path")) {
            let shown = paths::relative_to(&self.cwd, &paths::resolve(&self.cwd, Path::new(file)));
            if !self.context_files.contains(&shown) {
                self.context_files.push(shown);
            }
        }
        let status = |v: Option<&Value>| v.and_then(|v| serde_json::from_value::<TaskStatus>(v.clone()).ok());
        match name {
            "TodoWrite" => {
                let Some(todos) = input.get("todos").and_then(Value::as_array) else { return };
                let content = |t: &Value| t["content"].as_str().unwrap_or_default().to_string();
                let task = |t| Task {
                    content: content(t),
                    status: status(t.get("status")).unwrap_or_default(),
                    ..Task::default()
                };
                self.tasks = todos.iter().map(task).collect();
            }
            "TaskCreate" => {
                let Some(subject) = str_of("subject") else { return };
                self.tasks.push(Task { content: subject.into(), ..Task::default() });
            }
            "TaskUpdate" => {
                let number = |v: &Value| v.as_str().map_or_else(|| v.to_string(), Into::into);
                let numbers = |key: &str| -> Vec<String> {
                    input.get(key).and_then(Value::as_array).into_iter().flatten().map(number).collect()
                };
                let Some(id) = input.get("taskId").map(number) else { return };
                let mine = |t: &Task| t.id.as_deref() == Some(&id);
                if str_of("status") == Some("deleted") {
                    self.tasks.retain(|t| !mine(t));
                }
                for t in self.tasks.iter_mut().filter(|t| mine(t)) {
                    t.status = status(input.get("status")).unwrap_or(t.status);
                    if let Some(subject) = str_of("subject") {
                        t.content = subject.into();
                    }
                    if let Some(owner) = str_of("owner") {
                        t.owner = Some(owner.into()).filter(|o: &String| !o.is_empty());
                    }
                }
                // Said from either side: what it waits for, or what waits for it.
                let waits = numbers("addBlockedBy").into_iter().map(|n| (id.clone(), n));
                let held = numbers("addBlocks").into_iter().map(|n| (n, id.clone()));
                for (task, need) in waits.chain(held) {
                    let task = self.tasks.iter_mut().find(|t| t.id.as_ref() == Some(&task));
                    if let Some(t) = task.filter(|t| !t.needs.contains(&need)) {
                        t.needs.push(need);
                    }
                }
            }
            _ => {}
        }
    }

    /// The number of a new task comes only in the answer of `TaskCreate`: "Task #2 created".
    fn number_task(&mut self, tool_id: &str, answer: &str) {
        let Some(tool) = self.tool(tool_id).filter(|t| t.name == "TaskCreate") else { return };
        let subject = tool.input.get("subject").and_then(Value::as_str).unwrap_or_default().to_string();
        let number: String = answer
            .split_once('#')
            .map(|(_, n)| n.chars().take_while(char::is_ascii_digit).collect())
            .unwrap_or_default();
        if number.is_empty() {
            return;
        }
        if let Some(task) = self.tasks.iter_mut().rev().find(|t| t.id.is_none() && t.content == subject) {
            task.id = Some(number);
        }
    }

    /// What was said, both sides, whichever model answered, without asides. `None` when nothing was sent from here: a conversation that
    /// was only opened is not phx's to copy.
    pub fn conversation(&self) -> Option<Vec<Said>> {
        let blocks = without_asides(&self.blocks);
        if !blocks.iter().any(|b| matches!(&**b, Block::User(u) if u.at.is_some())) {
            return None;
        }
        let said = blocks.iter().filter_map(|b| match &**b {
            Block::User(u) => Some(Said { role: Role::User, text: u.text.clone(), uuid: u.uuid.clone() }),
            Block::Text(t) if !t.text.trim().is_empty() => {
                Some(Said { role: Role::Assistant, text: t.text.trim().into(), uuid: None })
            }
            _ => None,
        });
        Some(said.collect())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::session::Usage;
    use serde_json::json;

    pub(crate) fn tab() -> Tab {
        Tab::new("/work/a".into(), None)
    }
    pub(crate) fn run(tab: &mut Tab, events: impl IntoIterator<Item = SessionEvent>) {
        for e in events {
            tab.apply(e, Gathered::default());
        }
    }
    fn after(events: impl IntoIterator<Item = SessionEvent>) -> Tab {
        let mut t = tab();
        run(&mut t, events);
        t
    }
    fn send(tab: &mut Tab, text: &str, aside: bool) {
        tab.send(Sent { text: text.into(), aside, ..Sent::default() });
    }
    fn call(id: &str, name: &str, input: Value) -> SessionEvent {
        let input = input.as_object().unwrap().clone();
        SessionEvent::Assistant {
            content: vec![Content::ToolUse { id: id.into(), name: name.into(), input }],
            streamed: true,
        }
    }
    fn result(id: &str, text: &str, is_error: bool) -> SessionEvent {
        SessionEvent::ToolResult { id: id.into(), text: text.into(), is_error }
    }
    fn init(model: &str) -> SessionEvent {
        SessionEvent::Init {
            session_id: "s1".into(),
            model: model.into(),
            mcp: vec![],
            commands: vec![],
            agents: vec![],
        }
    }
    pub(crate) fn done(error: Option<&str>) -> SessionEvent {
        SessionEvent::Result {
            session_id: "s1".into(),
            is_error: error.is_some(),
            text: error.map(Into::into),
            usage: Usage::default(),
            context_window: Some(1000),
            turn_tokens: Default::default(),
        }
    }
    fn ask(id: &str) -> SessionEvent {
        SessionEvent::Permission {
            request_id: id.into(),
            tool: "Bash".into(),
            tool_id: id.into(),
            input: Input::new(),
            description: None,
        }
    }
    pub(crate) fn delta(key: &str, text: &str) -> SessionEvent {
        SessionEvent::TextDelta { key: key.into(), text: text.into() }
    }
    const EXIT: SessionEvent = SessionEvent::Exit { error: None };
    pub(crate) fn texts(tab: &Tab) -> Vec<&str> {
        tab.blocks
            .iter()
            .filter_map(|b| match &**b {
                Block::User(b) => Some(b.text.as_str()),
                Block::Text(b) => Some(b.text.as_str()),
                Block::Notice(b) => Some(b.text.as_str()),
                _ => None,
            })
            .collect()
    }
    fn queue(tab: &mut Tab, text: &str) {
        tab.queue.push(Queued { text: text.into(), ..Queued::default() });
    }
    fn asked(tab: &Tab) -> Option<&str> {
        tab.permission.as_ref().map(|p| p.request_id.as_str())
    }

    #[test]
    fn notes_go_with_the_next_message_but_an_aside_leaves_them() {
        let mut t = tab();
        t.shell("ls".into(), format!("START{}END", "y".repeat(9000)), 0);
        assert!(t.pending_context[0].contains("END") && !t.pending_context[0].contains("START"));
        send(&mut t, "q", true);
        assert_eq!(t.pending_context.len(), 1);
        send(&mut t, "q", false);
        assert!(t.pending_context.is_empty());
    }

    #[test]
    fn asides_leave_with_their_answers_and_only_they() {
        let mut t = tab();
        send(&mut t, "work", false);
        run(&mut t, [delta("a", "answer")]);
        send(&mut t, "side", true);
        run(&mut t, [delta("b", "side answer")]);
        t.drop_asides(true, false);
        let left = ["work", "answer", "side questions removed from context"];
        assert_eq!(texts(&t), left);
        t.drop_asides(true, false);
        assert_eq!(texts(&t), left, "nothing left to drop");
    }

    #[test]
    fn streamed_text_joins_its_own_block() {
        let t =
            after([SessionEvent::TextStart { key: "k1".into() }, delta("k1", "a"), delta("k2", "x"), delta("k1", "b")]);
        assert_eq!(texts(&t), ["ab", "x"]);
        let last =
            |streamed| after([SessionEvent::Assistant { content: vec![Content::Text("hello".into())], streamed }]);
        assert!(texts(&last(true)).is_empty(), "already streamed");
        assert_eq!(texts(&last(false)), ["hello"]);
    }

    #[test]
    fn a_block_that_did_not_change_is_the_same_pointer() {
        let mut t = after([delta("k1", "a"), delta("k2", "b")]);
        let before = t.blocks.clone();
        run(&mut t, [delta("k2", "c")]);
        assert!(Arc::ptr_eq(&before[0], &t.blocks[0]));
        assert!(!Arc::ptr_eq(&before[1], &t.blocks[1]));
    }

    fn used() -> Tab {
        let usage =
            Usage { input_tokens: 10, output_tokens: 5, cache_read_input_tokens: 100, cache_creation_input_tokens: 1 };
        let mut t = after([
            init("claude-x"),
            call("t1", "TaskCreate", json!({"subject": "do it"})),
            SessionEvent::Usage(usage),
            SessionEvent::Context { tokens: 999 },
        ]);
        t.cost_usd = Some(0.5);
        t.pending_context.push("note".into());
        t.context_files = vec!["CLAUDE.md".into(), "x.ts".into()];
        queue(&mut t, "later");
        t
    }

    #[test]
    fn a_new_conversation_starts_with_nothing_of_the_last() {
        let mut t = used();
        assert_eq!((t.tokens_in, t.tokens_out, t.cache_read), (111, 5, 100));
        let id = t.id.clone();
        t.new_conversation();
        assert_eq!((t.id.as_str(), t.name.as_str()), (id.as_str(), "a"));
        assert!(t.blocks.is_empty() && t.queue.is_empty() && t.tasks.is_empty() && t.pending_context.is_empty());
        assert_eq!((t.tokens_in, t.context_used, t.busy, t.cost_usd, &t.session_id), (0, 0, false, None, &None));
        assert_eq!(t.context_files, ["CLAUDE.md"]);
    }

    #[test]
    fn a_saved_one_opens_with_its_messages_and_numbers() {
        let mut t = used();
        let said = |role, text: &str| Said { role, text: text.into(), uuid: None };
        let usage = SavedUsage { tokens_in: 7, context_used: 3, ..SavedUsage::default() };
        t.open_conversation("old".into(), vec![said(Role::User, "q"), said(Role::Assistant, "r")], Some(usage));
        assert_eq!((t.session_id.as_deref(), t.tokens_in, t.context_used, t.cost_usd), (Some("old"), 7, 3, None));
        assert_eq!(texts(&t), ["q", "r"]);
        assert_eq!(t.conversation(), None, "only opened");
        send(&mut t, "more", false);
        assert_eq!(t.conversation().unwrap().len(), 3);
    }

    #[test]
    fn what_every_model_answered_is_kept() {
        for model in ["claude-x", "grok", "deepseek-v4-pro"] {
            let mut t = tab();
            send(&mut t, "q", false);
            t.model = Some(model.into());
            run(&mut t, [delta("k", "the answer")]);
            assert_eq!(t.conversation().unwrap().last().unwrap().text, "the answer", "{model}");
        }
    }

    #[test]
    fn rolling_leaves_only_the_notice_and_the_brief() {
        let mut t = used();
        t.roll("so far".into(), "rolled".into());
        assert_eq!(texts(&t), ["rolled"]);
        assert_eq!((t.folded_brief.as_deref(), t.folded_at.as_deref()), (Some("so far"), Some(t.blocks[0].id())));
        assert_eq!((t.context_used, &t.session_id), (0, &None));
    }

    #[test]
    fn a_tool_starts_once_gets_its_input_then_its_result() {
        let start = || SessionEvent::ToolStart { id: "t1".into(), name: "Bash".into() };
        let t = after([start(), start(), call("t1", "Bash", json!({"command": "ls"})), result("t1", "ok!", false)]);
        assert_eq!(t.blocks.len(), 1);
        let tool = t.tool("t1").unwrap();
        assert_eq!((tool.status, tool.result.as_deref()), (ToolStatus::Ok, Some("ok!")));
        assert_eq!(tool.input["command"], "ls");
        let failed = after([call("t1", "Bash", json!({})), result("t1", "no", true)]);
        assert_eq!(failed.tool("t1").unwrap().status, ToolStatus::Error);
    }

    #[test]
    fn a_denied_one_stays_denied_when_its_error_comes_back() {
        let mut t = after([call("t1", "Bash", json!({})), ask("t1")]);
        t.permission_done(false, None);
        run(&mut t, [result("t1", "denied", true)]);
        assert_eq!(t.tool("t1").unwrap().status, ToolStatus::Denied);
        assert!(t.permission.is_none());
    }

    #[test]
    fn always_is_remembered_only_when_chosen_and_asked() {
        let mut t = after([ask("t1"), ask("t2")]);
        t.permission_done(true, None);
        assert!(t.always_allow.is_empty());
        t.permission_done(true, Some("Bash".into()));
        t.permission_done(true, Some("Edit".into()));
        assert_eq!(t.always_allow, ["Bash"]);
    }

    #[test]
    fn requests_wait_for_their_turn_and_leave_with_it() {
        let mut t = after([init("m"), ask("1"), ask("2"), ask("3")]);
        assert_eq!(asked(&t), Some("1"));
        t.permission_done(true, None);
        assert_eq!(asked(&t), Some("2"));
        for end in [done(None), EXIT] {
            let mut t = t.clone();
            run(&mut t, [end]);
            assert_eq!((asked(&t), t.waiting.len()), (None, 0));
        }
    }

    #[test]
    fn keeps_the_file_before_and_after_an_edit() {
        let mut t = tab();
        let snapshot = Snapshot { path: "/work/a/x".into(), before: Some(b"old".to_vec()), after: None };
        let mut seen = Gathered::default();
        seen.snapshots.insert("t1".into(), snapshot);
        t.apply(call("t1", "Edit", json!({})), seen);
        assert!(!t.tool("t1").unwrap().undoable());
        let mut seen = Gathered::default();
        seen.after.insert("t1".into(), Some(b"new".to_vec()));
        t.apply(result("t1", "", false), seen);
        let tool = t.tool("t1").unwrap();
        assert!(tool.undoable());
        assert_eq!(tool.snapshot.as_ref().unwrap().after, Some(Some(b"new".to_vec())));
    }

    #[test]
    fn files_touched_are_listed_once() {
        let read = |id, path: &str| call(id, "Read", json!({"file_path": path}));
        let t = after([read("1", "/work/a/src/x.ts"), read("2", "src/x.ts"), read("3", "/etc/hosts")]);
        assert_eq!(t.context_files, ["src/x.ts", "/etc/hosts"]);
    }

    #[test]
    fn tasks_get_their_number_change_and_are_deleted_by_it() {
        let made = |last: Value| {
            let new = |id, subject: &str| call(id, "TaskCreate", json!({"subject": subject}));
            let numbered = [result("2", "Task #2 created", false), result("1", "Task #1 created", false)];
            let t = after([new("1", "one"), new("2", "two")].into_iter().chain(numbered).chain([call(
                "3",
                "TaskUpdate",
                last,
            )]));
            t.tasks.iter().map(|t| (t.id.clone().unwrap(), t.status)).collect::<Vec<_>>()
        };
        let (one, two) = ("1".to_string(), "2".to_string());
        assert_eq!(
            made(json!({"taskId": "1", "status": "completed"})),
            [(one.clone(), TaskStatus::Completed), (two, TaskStatus::Pending)]
        );
        assert_eq!(made(json!({"taskId": 2, "status": "deleted"})), [(one, TaskStatus::Pending)]);
    }

    #[test]
    fn a_task_is_told_what_it_waits_for_from_either_side() {
        let new = |id, subject: &str| call(id, "TaskCreate", json!({"subject": subject}));
        let t = after([
            new("1", "one"),
            result("1", "Task #1 created", false),
            new("2", "two"),
            result("2", "Task #2 created", false),
            new("3", "three"),
            result("3", "Task #3 created", false),
            call("4", "TaskUpdate", json!({"taskId": "3", "addBlockedBy": ["1", "1"], "owner": "tester"})),
            call("5", "TaskUpdate", json!({"taskId": 2, "addBlocks": [3]})),
        ]);
        assert_eq!(
            (&t.tasks[2].needs, t.tasks[2].owner.as_deref()),
            (&vec!["1".to_string(), "2".into()], Some("tester"))
        );
        assert!(t.tasks[..2].iter().all(|t| t.needs.is_empty()));
    }

    #[test]
    fn the_end_of_a_turn_frees_the_tab() {
        let busy = || {
            let mut t = tab();
            send(&mut t, "go", false);
            run(&mut t, [call("t1", "Bash", json!({})), ask("t1")]);
            t
        };
        for (end, shown) in
            [(done(None), 1), (done(Some("limit")), 2), (SessionEvent::Exit { error: Some("crashed".into()) }, 2)]
        {
            let mut t = busy();
            run(&mut t, [end]);
            assert!(!t.busy && !t.thinking && t.permission.is_none());
            assert_eq!(t.tool("t1").unwrap().status, ToolStatus::Error);
            assert_eq!(texts(&t).len(), shown);
        }
        assert!(after([EXIT]).blocks.is_empty(), "one that was idle says nothing");
    }

    #[test]
    fn a_message_taken_in_during_a_turn_joins_the_conversation() {
        let mut t = tab();
        queue(&mut t, "one");
        t.queue_sent(0, "u1".into());
        run(&mut t, [SessionEvent::Delivered { id: "u1".into() }]);
        assert_eq!((texts(&t), t.queue.len()), (vec!["one"], 0));
    }

    #[test]
    fn removing_one_already_sent_waits_for_the_cancel() {
        let mut t = tab();
        queue(&mut t, "one");
        t.queue_sent(0, "u1".into());
        t.queue_remove(0);
        assert!(t.queue[0].dropped);
        let cancelled = |ok| SessionEvent::Cancelled { id: "u1".into(), ok };
        let mut read = t.clone();
        run(&mut read, [cancelled(false), SessionEvent::Delivered { id: "u1".into() }]);
        assert_eq!(texts(&read), ["one"], "it had been read");
        run(&mut t, [cancelled(true)]);
        assert!(t.queue.is_empty());
    }

    #[test]
    fn a_stop_holds_the_queue() {
        let mut t = tab();
        t.hold(true);
        assert!(!t.held, "nothing to hold");
        queue(&mut t, "one");
        t.queue_sent(0, "u1".into());
        t.hold(true);
        run(&mut t, [SessionEvent::Cancelled { id: "u1".into(), ok: true }]);
        assert_eq!((t.held, t.queue[0].sent.as_ref()), (true, None));
        t.queue_remove(0);
        assert!(!t.held);
    }

    #[test]
    fn what_a_dead_process_had_not_read_is_queued_again() {
        let mut t = tab();
        queue(&mut t, "one");
        t.queue_sent(0, "u1".into());
        run(&mut t, [EXIT]);
        assert_eq!((t.queue.len(), t.queue[0].sent.as_ref()), (1, None));
    }

    #[test]
    fn an_edited_prompt_and_what_followed_leave_the_screen() {
        let mut t = tab();
        send(&mut t, "one", false);
        run(&mut t, [init("m")]);
        send(&mut t, "two", false);
        let id = t.blocks[1].id().to_string();
        t.rewind(&id, Some("a1".into()));
        assert_eq!((t.blocks.len(), t.session_id.as_deref(), t.rewind_to.as_deref()), (1, Some("s1"), Some("a1")));
    }

    #[test]
    fn a_tab_without_a_known_model_runs_on_the_default() {
        assert_eq!(tab().model_name(), model::ORCHESTRATOR);
        assert_eq!(Tab::new("/x".into(), Some("copilot".into())).model_name(), model::ORCHESTRATOR);
        let mut t = after([init("claude-x")]);
        t.pick_model(Some("opus".into()));
        assert_eq!((t.model_name(), &t.model), ("opus", &None));
    }

    #[test]
    fn blocks_have_the_shape_the_window_reads() {
        let mut t = after([call("t1", "Bash", json!({"command": "ls"}))]);
        t.team_event(
            SessionEvent::AgentStarted { id: "1".into(), name: "n".into(), task: "t".into(), background: true },
            5,
        );
        assert_eq!(
            serde_json::to_value(&*t.blocks[0]).unwrap(),
            json!({"kind": "tool", "id": "t1", "name": "Bash", "input": {"command": "ls"}, "status": "running", "undone": false})
        );
        let team = serde_json::to_value(&*t.blocks[1]).unwrap();
        assert_eq!(
            (&team["kind"], &team["agents"][0]["status"], &team["agents"][0]["startedAt"]),
            (&json!("team"), &json!("running"), &json!(5))
        );
        assert_eq!(serde_json::to_value(RunStatus::Ended(crate::session::AgentEnd::Ok)).unwrap(), "ok");
    }
}
