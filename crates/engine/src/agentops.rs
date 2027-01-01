//! Watches the agents of every tab and writes down what they do (`phx_domain::agentops`). It starts and
//! changes nothing, and stops only what is past its time. An agent is one Claude Code started, or a piece of work handed to DeepSeek.
use crate::{Engine, Refused};
use chrono::Utc;
use phx_base::{format::now_ms, paths};
use phx_domain::agentops::{self, Event, Use, What};
use phx_domain::model;
use phx_domain::session::{AgentEnd, Content, Input, ModelTokens, SessionEvent, ToSession, Usage};
use phx_domain::state::{Tab, Task, ToolStatus};
use phx_domain::tasks::{self, MAX_ATTEMPTS};
use phx_domain::team::{self, Role};
use phx_domain::unfinished::{self, Unfinished};
use phx_models::choices::claude_name;
use phx_models::deepseek;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

/// The tools that hand work over. The others of that server apply or discard what was done.
const HANDED: [&str; 3] = ["delegate_code", "extract", "summarize_document"];

#[derive(Default)]
pub(crate) struct Watched {
    /// The last run of each tab.
    runs: HashMap<String, String>,
    /// Executions that did not end.
    pub live: HashMap<String, Live>,
    /// The tasks of each tab as they were written down, and in which run.
    tasks: HashMap<String, (String, Vec<Task>)>,
    /// How many times agents failed at a task, by run and number: a new message of the user starts over.
    pub failed: HashMap<(String, String), u32>,
    /// Tabs whose conversation is answering, as it was written down.
    answering: HashSet<String>,
    /// The agents already written down; read from the file at the first need.
    registered: Option<HashSet<String>>,
    /// Agents that were cut short and can go on.
    pub unfinished: Vec<Unfinished>,
    /// Those the user asked to go on that did not start yet, and their tabs.
    pub asked: HashMap<String, String>,
    /// By tab, a message that goes on with an earlier run, and that run.
    pub goes_on: HashMap<String, (String, String)>,
    pub count: u64,
}

pub(crate) struct Live {
    pub tab: String,
    pub run: String,
    /// The number of the task it is for.
    task: Option<String>,
    pub worked: Duration,
    /// In minutes; none for one that is not of the team.
    limit: Option<u32>,
    /// phx is stopping it for its time.
    late: bool,
    /// The user, phx or the conversation wanted it to end.
    ended: bool,
    /// What is written, to go on with it another time; none for work handed to DeepSeek.
    pub kept: Option<Unfinished>,
}

impl Live {
    pub fn run_and_task(&self) -> Option<(String, String)> {
        Some((self.run.clone(), self.task.clone()?))
    }
}

/// The run a tab is in, and which of its agents did not end.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Current {
    pub tab: String,
    pub run: String,
    pub live: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AgentEvents {
    pub events: Vec<Event>,
    pub current: Vec<Current>,
    /// Those that were cut short and can go on.
    pub unfinished: Vec<Unfinished>,
    /// The fixed agents, as their files say now.
    pub team: Vec<Role>,
}

impl Watched {
    pub fn current(&self) -> Vec<Current> {
        // Also those of a run before the last one: they go on while the conversation answers something else.
        let live = |tab: &str| self.live.iter().filter(|(_, l)| l.tab == tab).map(|(id, _)| id.clone()).collect();
        self.runs.iter().map(|(tab, run)| Current { tab: tab.clone(), run: run.clone(), live: live(tab) }).collect()
    }
}

/// The name, the task and the model of a call that hands work to DeepSeek.
fn handed(tool: &str, input: &Input) -> Option<What> {
    let name = tool.strip_prefix("mcp__deepseek__").filter(|n| HANDED.contains(n))?;
    let text = |key: &str| input.get(key).and_then(|v| v.as_str()).unwrap_or_default();
    let level = if text("level") == "pro" { deepseek::PRO } else { deepseek::FLASH };
    let paid = name == "delegate_code";
    Some(What::Started {
        task_number: tasks::number(text("task")),
        name: name.into(),
        task: text("task").into(),
        provider: if paid { "deepseek" } else { "free" }.into(),
        model: paid.then(|| level.into()),
    })
}

/// A tool and what it works on, in a line.
fn doing(tool: &str, input: &Input, cwd: &Path) -> String {
    let of = |key: &str| input.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty());
    let file = of("file_path").map(|f| paths::relative_to(cwd, f.as_ref()));
    let on =
        file.or_else(|| ["command", "pattern", "query", "subject", "url"].iter().find_map(|k| of(k)).map(Into::into));
    on.map_or_else(|| tool.into(), |on| format!("{tool} · {on}"))
}

pub(crate) fn provider(model: &str) -> &'static str {
    if model::is_deepseek(model) {
        "deepseek"
    } else if model::is_free(model) {
        "free"
    } else if model::is_grok(model) {
        "grok"
    } else {
        "claude"
    }
}

/// The model behind a name of phx.
fn called(name: &str) -> String {
    if model::is_deepseek(name) { deepseek::api_name(name) } else { claude_name(name).into() }
}

/// The model of an agent, when it is known.
fn agent_model(own: &str, role: Option<&Role>) -> Option<String> {
    // The proxy gives every agent the model of the conversation, whatever its file says.
    if model::is_deepseek(own) {
        return Some(called(own));
    }
    role.map(|r| if r.model == "inherit" { called(own) } else { r.model.clone() })
}

/// What an answer of `name` used. Without the share of each model, all is of its own.
pub(crate) fn uses(provider: &str, name: &str, usage: Usage, by_model: &BTreeMap<String, ModelTokens>) -> Vec<Use> {
    let all = ModelTokens {
        input_tokens: usage.input_tokens,
        output_tokens: usage.output_tokens,
        cache_read_input_tokens: usage.cache_read_input_tokens,
        cache_creation_input_tokens: usage.cache_creation_input_tokens,
    };
    let alone = BTreeMap::from([(called(name), all)]);
    let some = (if by_model.is_empty() { &alone } else { by_model }).iter();
    some.filter(|(_, t)| **t != ModelTokens::default())
        .map(|(model, t)| Use {
            model: model.clone(),
            input: t.input_tokens + t.cache_creation_input_tokens,
            output: t.output_tokens,
            cached: t.cache_read_input_tokens,
            usd: match provider {
                "deepseek" => Some(deepseek::price(model, Utc::now()).cost(t)),
                "free" => Some(0.0),
                _ => None,
            },
        })
        .collect()
}

/// Adds the time that passed to those at work, and gives the ones that are past their limit now.
fn late(live: &mut HashMap<String, Live>, passed: Duration, asking: &HashSet<String>) -> Vec<String> {
    let mut over = vec![];
    for (id, l) in live.iter_mut().filter(|(_, l)| !asking.contains(&l.tab)) {
        l.worked += passed;
        if !l.late && l.limit.is_some_and(|m| l.worked >= Duration::from_secs(u64::from(m) * 60)) {
            l.late = true;
            over.push(id.clone());
        }
    }
    over
}

fn works(tab: &Tab, id: &str) -> bool {
    tab.running_agents().any(|a| a.id == id) || tab.tool(id).is_some_and(|t| t.status == ToolStatus::Running)
}

impl Engine {
    fn agent_event(&mut self, i: usize, run: String, agent: &str, what: What) {
        let event = Event { at: now_ms(), run, agent: agent.into(), what };
        let done = agentops::record(&agentops::file(), event, &self.tabs[i].cwd);
        self.told("what the agents do", done);
        self.watched.count += 1;
    }

    /// An event of an execution that did not end.
    fn live_event(&mut self, i: usize, agent: &str, what: What) {
        if let Some(run) = self.watched.live.get(agent).map(|l| l.run.clone()) {
            self.agent_event(i, run, agent, what);
        }
    }

    /// The run of what happens now: that of the user's message.
    fn run_of(&mut self, i: usize) -> String {
        let tab = &self.tabs[i];
        let turn = self.sessions.turns.get(&tab.id);
        let last = self.watched.runs.get(&tab.id);
        // A turn the program starts by itself goes on with what was asked before.
        let again = self.watched.goes_on.get(&tab.id).filter(|(shown, _)| turn.is_some_and(|t| t.prompt == *shown));
        if let Some((_, run)) = again.cloned() {
            // The same request, which is already written down.
            self.watched.runs.insert(tab.id.clone(), run.clone());
            return run;
        }
        let run = turn.map(|t| t.uuid.clone()).or_else(|| last.cloned()).unwrap_or_else(|| tab.id.clone());
        if last != Some(&run) {
            let title = turn.map(|t| t.prompt.clone()).unwrap_or_default();
            let what = What::Run {
                project: tab.name.clone(),
                title,
                provider: provider(tab.model_name()).into(),
                model: called(tab.model_name()),
            };
            self.watched.runs.insert(tab.id.clone(), run.clone());
            self.agent_event(i, run.clone(), "", what);
        }
        run
    }

    fn agent_started(&mut self, i: usize, id: &str, what: What) {
        let now = self.run_of(i);
        // One that was cut goes on where it was: in its request, and with the time it already worked.
        let cut = unfinished::get(id);
        let worked = cut.as_ref().map_or(Duration::ZERO, |a| Duration::from_millis(a.worked_ms));
        let failed = cut.as_ref().map_or(0, |a| a.failed);
        let run = cut.map_or(now, |a| a.run);
        self.watched.asked.remove(id);
        self.watched.unfinished.retain(|a| a.id != id);
        let (task, limit) = match &what {
            What::Started { task_number, name, .. } => {
                (task_number.clone(), team::load().into_iter().find(|r| r.id == *name).map(|r| r.minutes))
            }
            _ => (None, None),
        };
        let tab = self.tabs[i].id.clone();
        let live = Live { tab, run: run.clone(), task, worked, limit, late: false, ended: false, kept: None };
        if let Some(key) = live.run_and_task().filter(|_| failed > 0) {
            let known = self.watched.failed.entry(key).or_default();
            *known = failed.max(*known);
        }
        self.watched.live.insert(id.into(), live);
        self.agent_event(i, run, id, what);
    }

    fn agent_ended(&mut self, i: usize, id: &str, status: AgentEnd, report: Option<String>) {
        let meant = self.watched.live.get(id).is_some_and(|l| l.ended);
        self.part_with_agent(id, status == AgentEnd::Stopped && !meant);
        let Some(live) = self.watched.live.remove(id) else { return };
        // It may have ended by itself just before.
        let limit = live.limit.filter(|_| live.late && status == AgentEnd::Stopped);
        if let Some(task) = live.task.filter(|_| status == AgentEnd::Error || limit.is_some()) {
            *self.watched.failed.entry((live.run.clone(), task)).or_default() += 1;
        }
        self.agent_event(i, live.run, id, What::Ended { status, limit, report });
        self.look_for_unfinished();
    }

    /// Why an agent the model wants to start may not, for the model; it is written down too.
    pub(crate) fn hold_agent(&mut self, i: usize, tool: &str, input: &Input) -> Option<String> {
        if tool == crate::unfinished::SEND {
            return self.hold_message(i, input);
        }
        if !["Agent", "Task"].contains(&tool) {
            return None;
        }
        let task = tasks::number(input.get("description")?.as_str()?)?;
        let run = self.run_of(i);
        let failed = self.watched.failed.get(&(run.clone(), task.clone())).copied().unwrap_or(0);
        let tired = (failed >= MAX_ATTEMPTS).then(|| {
            format!("Agents failed {failed} times at task #{task}. Do not start another one: tell the user what failed and ask how to go on.")
        });
        let why = tired.or_else(|| tasks::held(&self.tabs[i].tasks, &task))?;
        self.agent_event(i, run, "", What::Held { task, why: why.clone() });
        Some(why)
    }

    pub(crate) fn stop_agent(&mut self, id: &str) -> Result<(), Refused> {
        let at = self.watched.live.get(id).and_then(|l| self.at(&l.tab)).ok_or("this agent is not working any more")?;
        if !self.tabs[at].running_agents().any(|a| a.id == id) {
            return Err("work handed to DeepSeek stops only with the whole answer".into());
        }
        self.order(at, ToSession::StopAgent { id: id.into() });
        if let Some(live) = self.watched.live.get_mut(id) {
            live.ended = true;
        }
        Ok(())
    }

    /// Counts the time agents worked, and stops those past their limit.
    pub(crate) fn stop_late_agents(&mut self, passed: Duration) {
        let asking: HashSet<String> =
            self.tabs.iter().filter(|t| t.permission.is_some()).map(|t| t.id.clone()).collect();
        for id in late(&mut self.watched.live, passed, &asking) {
            // What cannot be stopped alone has no limit.
            let _ = self.stop_agent(&id);
        }
    }

    /// Writes down what changed in the list of tasks.
    pub(crate) fn watch_tasks(&mut self, i: usize) {
        let tab = &self.tabs[i];
        let now: Vec<Task> = tab.tasks.iter().filter(|t| t.id.is_some()).cloned().collect();
        let old = self.watched.tasks.get(&tab.id);
        if old.map_or(now.is_empty(), |(_, tasks)| *tasks == now) {
            return;
        }
        let old = old.cloned();
        let id = tab.id.clone();
        let run = self.run_of(i);
        // In another run they are written again, all: each run is read by itself.
        let before = old.filter(|(r, _)| *r == run).map(|(_, tasks)| tasks).unwrap_or_default();
        for t in now.iter().filter(|t| !before.contains(t)) {
            let Task { id: Some(task), content, status, needs, owner } = t.clone() else { continue };
            self.agent_event(i, run.clone(), "", What::Task { task, title: content, status, needs, owner });
        }
        for task in before.iter().filter(|t| !now.iter().any(|n| n.id == t.id)).filter_map(|t| t.id.clone()) {
            self.agent_event(i, run.clone(), "", What::Dropped { task });
        }
        self.watched.tasks.insert(id, (run, now));
    }

    /// An agent Claude Code offers for the first time, from phx, the user, a project or a plugin.
    fn register(&mut self, i: usize, names: &[String]) {
        let known = self.watched.registered.get_or_insert_with(|| {
            let events = agentops::read(&agentops::file());
            events.into_iter().filter(|e| e.what == What::Registered).map(|e| e.agent).collect()
        });
        let new: Vec<String> = names.iter().filter(|n| known.insert((*n).clone())).cloned().collect();
        for name in new {
            self.agent_event(i, String::new(), &name, What::Registered);
        }
    }

    /// The conversation is done with a message, or was stopped.
    pub(crate) fn answer_ended(&mut self, i: usize, status: AgentEnd, report: Option<String>) {
        if self.watched.answering.remove(&self.tabs[i].id)
            && let Some(run) = self.watched.runs.get(&self.tabs[i].id).cloned()
        {
            self.agent_event(i, run, "", What::Ended { status, limit: None, report });
        }
    }

    /// What an answer used, when it is known. It goes to the last run of the tab, also for what its agents did after it.
    pub(crate) fn answer_used(&mut self, i: usize, models: Vec<Use>) {
        if let Some(run) = self.watched.runs.get(&self.tabs[i].id).cloned().filter(|_| !models.is_empty()) {
            self.agent_event(i, run, "", What::Used { models });
        }
    }

    /// Before the tab takes the event in.
    pub(crate) fn watch_agents(&mut self, i: usize, event: &SessionEvent) {
        match event {
            SessionEvent::Init { agents, .. } => {
                self.register(i, agents);
                self.run_of(i);
                self.watched.answering.insert(self.tabs[i].id.clone());
            }
            SessionEvent::Result { is_error, text, .. } => {
                let status = if *is_error { AgentEnd::Error } else { AgentEnd::Ok };
                self.answer_ended(i, status, text.clone().filter(|_| *is_error));
            }
            SessionEvent::AgentStarted { id, name, task, .. } => {
                // One that goes on is who it was, also when the program does not say it again.
                let cut = unfinished::get(id);
                let (name, task) = cut.as_ref().map_or((name, task), |a| (&a.name, &a.task));
                let own = self.tabs[i].model_name().to_string();
                let role = team::load().into_iter().find(|r| r.id == *name);
                let model = agent_model(&own, role.as_ref());
                let what = What::Started {
                    task_number: tasks::number(task),
                    name: name.clone(),
                    task: task.clone(),
                    provider: provider(&own).into(),
                    model,
                };
                self.agent_started(i, id, what);
                self.keep_agent(i, id, name, task);
            }
            SessionEvent::AgentProgress { id, doing, actions, tokens } => {
                if let Some(kept) = self.watched.live.get_mut(id).and_then(|l| l.kept.as_mut()) {
                    (kept.doing, kept.actions) = (doing.clone(), *actions);
                }
                self.live_event(i, id, What::Action { doing: doing.clone(), actions: *actions, tokens: *tokens });
            }
            SessionEvent::AgentEnded { id, status, report, tokens } => {
                if self.watched.live.contains_key(id) {
                    return self.agent_ended(i, id, *status, report.clone());
                }
                let known = self.watched.runs.get(&self.tabs[i].id).cloned();
                if let (Some(report), Some(run)) = (report.clone(), known) {
                    self.agent_event(i, run, id, What::Reported { report, tokens: *tokens });
                }
            }
            SessionEvent::Assistant { content, .. } => {
                for part in content {
                    let Content::ToolUse { id, name, input } = part else { continue };
                    let stopped = input.get("task_id").and_then(|v| v.as_str()).filter(|_| name == "TaskStop");
                    if let Some(live) = stopped.and_then(|id| self.watched.live.get_mut(id)) {
                        live.ended = true;
                    }
                    if self.watched.live.contains_key(id) {
                        continue;
                    }
                    if let Some(what) = handed(name, input) {
                        self.agent_started(i, id, what);
                    } else if !["Agent", "Task"].contains(&name.as_str()) {
                        let actions = self.sessions.turns.get(&self.tabs[i].id).map_or(0, |t| t.tools);
                        let doing = doing(name, input, &self.tabs[i].cwd);
                        let run = self.run_of(i);
                        self.agent_event(i, run, "", What::Action { doing, actions, tokens: None });
                    }
                }
            }
            SessionEvent::Permission { tool_id, tool, .. } => {
                let why = if self.judges(tool) { "the reviewer" } else { "your permission" };
                self.live_event(i, tool_id, What::Waiting { why: why.into() });
            }
            SessionEvent::ToolResult { id, text, is_error } if self.watched.live.contains_key(id) => {
                let denied = self.tabs[i].tool(id).is_some_and(|t| t.status == ToolStatus::Denied);
                let status = match (denied, is_error) {
                    (true, _) => AgentEnd::Stopped,
                    (_, true) => AgentEnd::Error,
                    _ => AgentEnd::Ok,
                };
                self.agent_ended(i, id, status, Some(text.clone()));
            }
            _ => {}
        }
    }

    /// The user allowed what it waited for.
    pub(crate) fn agent_resumed(&mut self, i: usize, id: &str) {
        self.live_event(i, id, What::Resumed);
    }

    /// Those whose program, turn or tab is gone never say that they ended.
    pub(crate) fn end_lost_agents(&mut self) {
        let lost = |(id, live): (&String, &Live)| {
            // Only the folder is needed of it, to mask what is written.
            let Some(i) = self.at(&live.tab) else { return Some((id.clone(), self.active)) };
            let tab = &self.tabs[i];
            // One the user denied still answers, while the turn lasts.
            let denied = tab.busy && tab.tool(id).is_some_and(|t| t.status == ToolStatus::Denied);
            (!works(tab, id) && !denied).then(|| (id.clone(), i))
        };
        let all: Vec<(String, usize)> = self.watched.live.iter().filter_map(lost).collect();
        for (id, i) in all {
            self.agent_ended(i, &id, AgentEnd::Stopped, None);
        }
        let over = |tab: &Tab| !tab.busy && self.watched.answering.contains(&tab.id);
        let over: Vec<usize> = (0..self.tabs.len()).filter(|i| over(&self.tabs[*i])).collect();
        for i in over {
            self.answer_ended(i, AgentEnd::Stopped, None);
        }
        let open: Vec<String> = self.tabs.iter().map(|t| t.id.clone()).collect();
        self.watched.goes_on.retain(|tab, _| open.contains(tab));
        self.watched.runs.retain(|tab, _| open.contains(tab));
        self.watched.answering.retain(|tab| open.contains(tab));
        self.watched.tasks.retain(|tab, _| open.contains(tab));
        let runs: Vec<&String> = self.watched.runs.values().collect();
        self.watched.failed.retain(|(run, _), _| runs.contains(&run));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn of(tool: &str, input: Value) -> Option<(String, String, Option<String>)> {
        match handed(tool, input.as_object().unwrap())? {
            What::Started { name, provider, model, .. } => Some((name, provider, model)),
            _ => None,
        }
    }

    #[test]
    fn only_work_handed_over_is_an_agent() {
        let code = |level: Value| of("mcp__deepseek__delegate_code", json!({"task": "t", "level": level}));
        assert_eq!(code(json!("pro")).unwrap().2.as_deref(), Some(deepseek::PRO));
        assert_eq!(
            code(Value::Null).unwrap(),
            ("delegate_code".into(), "deepseek".into(), Some(deepseek::FLASH.into()))
        );
        assert_eq!(of("mcp__deepseek__extract", json!({})).unwrap(), ("extract".into(), "free".into(), None));
        assert!(of("mcp__deepseek__apply_delegation", json!({})).is_none() && of("Bash", json!({})).is_none());
    }

    #[test]
    fn with_deepseek_every_agent_runs_on_it_and_has_a_price() {
        let role = |model: &str| Role {
            id: "r".into(),
            name: "r".into(),
            description: String::new(),
            model: model.into(),
            can: vec![],
            minutes: 1,
            standing: team::Standing::Ready,
            prompt: String::new(),
            path: String::new(),
        };
        let of = |own: &str, role: Option<Role>| agent_model(own, role.as_ref());
        assert_eq!(of("deepclaude-pro", Some(role("haiku"))).as_deref(), Some(deepseek::PRO));
        assert_eq!(of("deepclaude-flash", None).as_deref(), Some(deepseek::FLASH));
        assert_eq!(of("orchestrator", Some(role("inherit"))).as_deref(), Some("sonnet"));
        assert_eq!((of("opus", Some(role("haiku"))).as_deref(), of("opus", None)), (Some("haiku"), None));

        let usage = Usage { input_tokens: 10, output_tokens: 5, ..Usage::default() };
        let alone = uses("deepseek", "deepclaude-pro", usage, &BTreeMap::new());
        assert!(alone[0].model == deepseek::PRO && alone[0].usd.unwrap() > 0.0, "{alone:?}");
        let tokens = ModelTokens { input_tokens: 1, cache_creation_input_tokens: 2, ..ModelTokens::default() };
        let by_model = BTreeMap::from([("idle".into(), ModelTokens::default()), ("opus".into(), tokens)]);
        let share = uses("claude", "orchestrator", usage, &by_model);
        assert_eq!(share, [Use { model: "opus".into(), input: 3, output: 0, cached: 0, usd: None }]);
    }

    #[test]
    fn an_agent_is_late_once_and_not_for_the_time_it_waited_for_the_user() {
        let one = |tab: &str, limit| Live {
            tab: tab.into(),
            run: "r".into(),
            task: None,
            worked: Duration::ZERO,
            limit,
            late: false,
            ended: false,
            kept: None,
        };
        let mut live = HashMap::from([
            ("a".into(), one("t", Some(1))),
            ("asks".into(), one("u", Some(1))),
            ("free".into(), one("t", None)),
        ]);
        let asking = HashSet::from(["u".to_string()]);
        let mut pass = |seconds, asking: &HashSet<String>| late(&mut live, Duration::from_secs(seconds), asking);
        assert!(pass(59, &asking).is_empty());
        assert_eq!(pass(1, &asking), ["a"]);
        assert!(pass(1, &asking).is_empty());
        assert!(pass(59, &HashSet::new()).is_empty());
        assert_eq!(pass(1, &HashSet::new()), ["asks"]);
    }
}
