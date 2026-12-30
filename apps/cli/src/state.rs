//! What the engine last said, put together from its patches.
use phx_domain::state::Block;
use phx_engine::wire::*;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct State {
    pub app: AppInfo,
    pub tab: TabInfo,
    pub tickets: Vec<TicketRow>,
    pub overlay: Option<Overlay>,
    pub commands: Vec<Command>,
    pub logs: Option<LogsInfo>,
    pub lines: Vec<LogLine>,
    pub blocks: Vec<Arc<Block>>,
}

impl State {
    /// From the first patch, which has everything.
    pub fn new(patch: Patch) -> Option<Self> {
        let mut state = Self {
            app: patch.app.clone()?,
            tab: patch.tab.clone()?,
            tickets: vec![],
            overlay: None,
            commands: vec![],
            logs: None,
            lines: vec![],
            blocks: vec![],
        };
        state.apply(patch);
        Some(state)
    }

    pub fn apply(&mut self, patch: Patch) {
        let Patch { app, tab, tickets, overlay, commands, logs, log_lines, blocks } = patch;
        let other_tab = tab.as_ref().is_some_and(|t| t.id != self.tab.id);
        self.app = app.unwrap_or_else(|| self.app.clone());
        self.tab = tab.unwrap_or_else(|| self.tab.clone());
        self.tickets = tickets.unwrap_or_else(|| std::mem::take(&mut self.tickets));
        self.overlay = overlay.unwrap_or_else(|| self.overlay.take());
        self.commands = commands.unwrap_or_else(|| std::mem::take(&mut self.commands));
        self.logs = logs.unwrap_or_else(|| self.logs.take());
        if log_lines.first().zip(self.lines.last()).is_some_and(|(new, old)| new.id <= old.id) {
            self.lines.clear();
        }
        self.lines.extend(log_lines);
        let first = self.logs.as_ref().map_or(u64::MAX, |l| l.first);
        self.lines.retain(|l| l.id >= first);
        if other_tab {
            self.blocks.clear();
        }
        let Some(blocks) = blocks else { return };
        self.blocks.truncate(blocks.length);
        for (at, WireBlock(block)) in blocks.set {
            match self.blocks.get_mut(at) {
                Some(old) => *old = block,
                None => self.blocks.push(block),
            }
        }
        for (at, more) in blocks.add {
            if let Some(Block::Text(text)) = self.blocks.get_mut(at).map(Arc::make_mut) {
                text.text.push_str(&more);
            }
        }
    }

    pub fn block(&self, id: &str) -> Option<&Block> {
        self.blocks.iter().map(|b| &**b).find(|b| b.id() == id)
    }
}
