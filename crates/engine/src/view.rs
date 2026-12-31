//! The state as the front-ends see it.
use crate::overlay::{Open, Purpose};
use crate::wire::*;
use crate::{Engine, VERSION, commands};
use chrono::Utc;
use phx_base::paths;
use phx_domain::state::{Block, Queued, Tab};
use phx_domain::tickets::{self, Status, Ticket};
use phx_domain::{edits, model, test_runner};
use phx_models::{choices, deepseek, free};
use std::time::Duration;
use tokio::time::Instant;

const MAX_LINES: usize = 1000;
const LONG_LINE: usize = 4000;

pub fn ticket_row(t: &Ticket) -> TicketRow {
    TicketRow {
        id: t.id,
        title: t.title.clone(),
        status: t.status,
        scope: t.scope.clone(),
        result: t.result.clone(),
        opened: tickets::short_when(&t.created),
        closed: (t.status != Status::Open).then(|| tickets::short_when(t.delivered.as_deref().unwrap_or(&t.updated))),
        duration: t.minutes.map(tickets::duration),
    }
}

impl Engine {
    pub(crate) fn publish(&mut self) {
        if self.clients.is_empty() {
            return;
        }
        let view = self.view();
        self.clients.retain(|_, client| {
            let Some(patch) = view.since(client.sent.as_ref()) else { return true };
            client.sent = Some(view.clone());
            client.to.send(patch).is_ok()
        });
    }

    fn view(&mut self) -> View {
        let logs = self.logs.as_ref();
        let lines: Vec<LogLine> = logs.map_or(vec![], |l| {
            let from = l.lines.len().saturating_sub(MAX_LINES);
            let line = |l: &crate::logs::Line| LogLine {
                id: l.id,
                text: phx_base::text::head(&l.text, LONG_LINE).into(),
                level: l.level,
                entry: l.entry,
            };
            l.lines[from..].iter().map(line).collect()
        });
        let info = logs.map(|l| LogsInfo {
            spec: l.spec.clone(),
            live: l.live,
            tests: l.tests,
            score: l.tests.then(|| self.score()).flatten(),
            first: lines.first().map_or(l.next_id(), |l| l.id),
        });
        View {
            app: self.app_info(),
            tab: tab_info(self.tab()),
            tickets: self.tickets.iter().map(ticket_row).collect(),
            overlay: self.overlay_info(),
            commands: self.command_list(),
            logs: info,
            lines,
            blocks: self.tab().blocks.clone(),
        }
    }

    pub(crate) fn score(&self) -> Option<Score> {
        let lines: Vec<&str> = self.logs.as_ref()?.lines.iter().map(|l| l.text.as_str()).collect();
        test_runner::score(&lines).map(|s| Score { pass: s.pass, fail: s.fail })
    }

    fn model_list(&mut self) -> Vec<ModelInfo> {
        // It looks for programs and keys on the disk: not at every patch.
        if self.models.0.is_none_or(|at| at.elapsed() > Duration::from_secs(10)) {
            let info = |c: &choices::Choice| ModelInfo {
                id: c.id,
                label: c.label,
                group: c.group,
                detail: c.detail,
                unavailable: choices::unavailable(c.group),
            };
            self.models = (Some(Instant::now()), choices::CHOICES.iter().map(info).collect());
        }
        self.models.1.clone()
    }

    fn app_info(&mut self) -> AppInfo {
        let models = self.model_list();
        let name = self.tab().model_name();
        let (paid, free) = (model::is_deepseek(name), model::is_free(name));
        let agent = self.agent().map(|a| AgentName { id: a.id.clone(), name: a.name.clone() });
        let head = |t: &Tab| TabHead {
            id: t.id.clone(),
            name: t.name.clone(),
            cwd: paths::tilde(&t.cwd),
            busy: t.busy,
            unread: t.unread,
            asking: t.permission.as_ref().is_some_and(|p| !p.judging),
        };
        AppInfo {
            version: VERSION,
            tabs: self.tabs.iter().map(head).collect(),
            active: self.active,
            theme: self.settings.theme.clone(),
            effort: self.settings.effort.clone(),
            agent: agent.unwrap_or_else(|| AgentName { id: String::new(), name: "Default".into() }),
            details: self.settings.details,
            redact: self.settings.redact,
            tickets: self.settings.tickets,
            limits: match (model::is_grok(name), paid || free) {
                (true, _) => self.grok_limits.clone(),
                (_, true) => None,
                _ => self.limits.clone(),
            },
            deepseek: paid.then(|| {
                let (peak, until) = deepseek::peak(Utc::now());
                DeepseekInfo { balance: self.balance, peak, until: until.to_rfc3339() }
            }),
            free: free.then(|| FreeInfo {
                used: free::Quota::default().used(),
                limit: free::Quota::limit(),
                warn_at: free::Quota::warn_at(),
            }),
            economy: model::is_orchestrator(name) && self.economy(),
            models,
            agent_events: self.watched.count,
            update: self.update.clone(),
        }
    }

    fn overlay_info(&self) -> Option<Overlay> {
        Some(match self.overlay.as_ref()? {
            Open::Prompt { purpose, title, value, error } => {
                let secret = matches!(purpose, Purpose::Secret(_) | Purpose::Key(..));
                let value = if secret { String::new() } else { value.clone() };
                Overlay::Prompt { name: purpose.name(), title: title.clone(), secret, value, error: error.clone() }
            }
            Open::File(f) => Overlay::File {
                label: f.label.clone(),
                text: f.text.clone(),
                error: f.error.clone(),
                note: f.is_note(),
                busy: f.busy,
                can_restore: f.before.is_some(),
                agent: f.is_agent(),
            },
            Open::Models => Overlay::Models,
            Open::Agents => Overlay::Agents,
            Open::Tickets { all } => Overlay::Tickets { all: *all },
            Open::Flows => {
                let row = |f: &phx_domain::flows::Flow| FlowRow {
                    name: f.name.clone(),
                    description: f.description.clone(),
                    trigger: f.trigger.label(),
                    steps: f.steps.iter().map(|s| StepRow { text: s.text.clone(), shell: s.shell }).collect(),
                    body: f.body.clone(),
                    path: paths::tilde(&f.path),
                    runs: f.runnable(),
                };
                Overlay::Flows { list: self.flows.iter().map(row).collect() }
            }
            Open::Notes(notes) => {
                let row = |n: &phx_domain::notes::Note| {
                    let at: chrono::DateTime<chrono::Local> = n.modified.into();
                    NoteRow { title: n.title.clone(), changed: at.format("%d/%m %H:%M").to_string() }
                };
                Overlay::Notes { list: notes.iter().map(row).collect() }
            }
            Open::Usage { text, error } => Overlay::Usage { text: text.clone(), error: error.clone() },
            Open::Report { title, text } => Overlay::Report { title: title.clone(), text: text.clone() },
        })
    }

    fn command_list(&self) -> Vec<Command> {
        let command = |name: &str, description: &str| Command { name: name.into(), description: description.into() };
        let own = commands::OWN.iter().map(|(name, description)| command(name, description));
        let mut all: Vec<Command> = own.collect();
        let claude = commands::CLAUDE.iter().map(|(name, description)| command(name, description));
        let more = self.commands.iter().map(|name| command(name, "Claude Code skill / command"));
        for c in claude.chain(more) {
            if !all.iter().any(|known| known.name == c.name) {
                all.push(c);
            }
        }
        all.retain(|c| self.no_use(&c.name).is_none());
        all
    }
}

fn tab_info(t: &Tab) -> TabInfo {
    let asked = |b: &&std::sync::Arc<Block>| matches!(&***b, Block::User(_));
    let since = || match t.blocks.iter().rev().find(asked).map(|b| &**b) {
        Some(Block::User(u)) => u.at,
        _ => None,
    };
    let waiting = |q: &Queued| Waiting {
        text: q.display.as_ref().unwrap_or(&q.text).clone(),
        aside: q.aside,
        editable: q.images.is_empty() && q.reply.is_none(),
    };
    TabInfo {
        id: t.id.clone(),
        cwd: paths::tilde(&t.cwd),
        name: t.name.clone(),
        branch: t.branch.clone(),
        session_id: t.session_id.clone(),
        busy: t.busy,
        thinking: t.thinking,
        mode: t.mode,
        model: t.model_name().into(),
        model_label: choices::label(t.model_name()).into(),
        permission: t.permission.as_ref().map(|p| Asking {
            request_id: p.request_id.clone(),
            tool_name: p.tool.clone(),
            tool_id: p.tool_id.clone(),
            input: p.input.clone(),
            description: p.description.clone(),
            editable: edits::editable_field(&p.input, &p.tool),
            diff: t.tool(&p.tool_id).and_then(|b| b.diff.clone()),
            danger: p.danger.map(|d| d.label()),
            judging: p.judging,
        }),
        queue: t.queue.iter().filter(|q| !q.dropped).map(waiting).collect(),
        held: t.held,
        tasks: t.tasks.clone(),
        context_used: t.context_used,
        context_window: t.context_window,
        tokens_in: t.tokens_in,
        tokens_out: t.tokens_out,
        cache_read: t.cache_read,
        since: if t.busy { since() } else { None },
        files: t.context_files.clone(),
        mcp: t.mcp.clone(),
        cost_usd: t.cost_usd,
    }
}
