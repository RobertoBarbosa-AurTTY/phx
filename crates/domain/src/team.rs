//! The team: the roles the chat may hand work to, when that is worth it, and the agents as the chat shows them.
//! Agents spend the plan much faster than one conversation, so each one is asked for (`always_ask`).
use crate::agents::{notes_in, slug};
use crate::model;
use crate::session::{AgentEnd, SessionEvent};
use crate::state::{AgentLog, AgentRun, Block, RunStatus, Tab, TeamBlock};
use crate::tasks::MAX_ATTEMPTS;
use phx_base::{files, format::now_ms, frontmatter, paths, text};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How many agents run at the same time.
pub const MAX_TEAM: usize = 3;
/// No new action for this long is worth a look. Not proof of a stall: a long test is quiet too.
pub const QUIET_MS: i64 = 90_000;
/// How long an agent of the team may work, when its file does not say. The time it waits for the user does not count.
pub const MINUTES: u32 = 30;
const LOG_MAX: usize = 20;
const REPORT_MAX: usize = 4000;

/// What a role may do; the words of `can:` in its file.
const CAN: [(&str, &[&str]); 3] =
    [("read", &["Read", "Grep", "Glob"]), ("edit", &["Edit", "Write"]), ("test", &["Bash"])];

const SEEDS: [(&str, &str); 6] = [
    ("architect", include_str!("../seeds/team/architect.md")),
    ("developer", include_str!("../seeds/team/developer.md")),
    ("debugger", include_str!("../seeds/team/debugger.md")),
    ("tester", include_str!("../seeds/team/tester.md")),
    ("reviewer", include_str!("../seeds/team/reviewer.md")),
    ("researcher", include_str!("../seeds/team/researcher.md")),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Ready,
    /// `enabled: no` in its file.
    Off,
    /// Its model is of DeepSeek: it works in a conversation that is with DeepSeek too. An agent cannot use another provider
    /// than the session it is in.
    Deepseek,
    /// Its model runs no agents.
    Unconnected,
}

/// A fixed agent of the team: a Markdown file of the user. Not read from the project, which is not trusted.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Role {
    /// The file name without `.md`: how the model calls it.
    pub id: String,
    pub name: String,
    pub description: String,
    pub model: String,
    pub can: Vec<&'static str>,
    /// After these minutes at work, phx stops it.
    pub minutes: u32,
    pub standing: Standing,
    pub prompt: String,
    pub path: String,
}

pub fn folder() -> PathBuf {
    paths::config().join("team")
}

/// The first time, the folder comes with the roles to start from.
pub fn seed() -> io::Result<()> {
    if folder().exists() {
        return Ok(());
    }
    SEEDS.iter().try_for_each(|(id, text)| files::write(&folder().join(format!("{id}.md")), text))
}

fn parse(text: &str, path: &Path) -> Role {
    let (mut meta, body) = frontmatter::read(text).unwrap_or((Default::default(), text));
    let mut take = |key: &str| meta.remove(key).filter(|v| !v.is_empty());
    let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let model = take("model").unwrap_or_else(|| "inherit".into());
    let words = take("can").unwrap_or_default().to_lowercase();
    let said = |word: &str| words.split([',', ' ']).any(|w| w == word);
    let off = take("enabled").is_some_and(|v| ["no", "false", "off"].contains(&v.to_lowercase().as_str()));
    let none = model::is_free(&model) || model::is_grok(&model);
    Role {
        name: take("name").unwrap_or_else(|| id.clone()),
        description: take("description").unwrap_or_default(),
        // Reading is the least one can do.
        can: CAN.iter().map(|(word, _)| *word).filter(|w| *w == "read" || said(w)).collect(),
        minutes: take("minutes").and_then(|m| m.parse().ok()).filter(|m| *m > 0).unwrap_or(MINUTES),
        standing: match (off, none) {
            (true, _) => Standing::Off,
            (_, true) => Standing::Unconnected,
            _ if model::is_deepseek(&model) => Standing::Deepseek,
            _ => Standing::Ready,
        },
        model,
        prompt: body.trim().into(),
        path: paths::tilde(path),
        id,
    }
}

/// What the user wrote in the form of an agent.
#[derive(Clone, Debug, Deserialize)]
pub struct Draft {
    /// None: a new one, whose file is named after it.
    pub id: Option<String>,
    pub name: String,
    pub description: String,
    pub model: String,
    pub can: Vec<String>,
    pub minutes: u32,
    pub enabled: bool,
    pub prompt: String,
}

const NEW: &str = "---\nname:\ndescription:\nmodel:\n# read, edit, test\ncan:\nminutes:\nenabled:\n---\n";

/// Writes the file of an agent. What phx does not know in its header stays.
pub fn save(draft: &Draft) -> Result<(), String> {
    save_in(&folder(), draft)
}

fn save_in(folder: &Path, draft: &Draft) -> Result<(), String> {
    let line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (name, model) = (line(&draft.name), line(&draft.model));
    if name.is_empty() {
        return Err("the agent needs a name".into());
    }
    if model != "inherit" && (!model::is_known(&model) || model::is_orchestrator(&model)) {
        return Err(format!("no agent runs on the model \"{model}\""));
    }
    let (path, old) = match &draft.id {
        // Only a file that is there: an id is never a way to another folder.
        Some(id) => {
            let found = notes_in(folder).into_iter().find(|(p, _)| p.file_stem().is_some_and(|s| s == id.as_str()));
            found.ok_or("the file of this agent is gone")?
        }
        None => {
            let id = slug(&name);
            if id.is_empty() {
                return Err("the name needs letters or numbers".into());
            }
            let path = folder.join(format!("{id}.md"));
            if path.exists() {
                return Err(format!("there is already an agent called {id}"));
            }
            (path, NEW.into())
        }
    };
    let can: Vec<&str> =
        CAN.iter().map(|(w, _)| *w).filter(|w| *w == "read" || draft.can.iter().any(|c| c == w)).collect();
    // The quotes around a value are not part of it.
    let quoted =
        |s: String| if s.starts_with(['"', '\'']) || s.ends_with(['"', '\'']) { format!("\"{s}\"") } else { s };
    let mut fields = vec![
        ("name", quoted(name)),
        ("description", quoted(line(&draft.description))),
        ("model", model),
        ("can", can.join(", ")),
        ("minutes", draft.minutes.max(1).to_string()),
        ("enabled", if draft.enabled { "yes" } else { "no" }.into()),
    ];
    let mut out = String::from("---\n");
    let header = frontmatter::read(&old).map(|_| old.lines().skip(1).take_while(|l| *l != "---"));
    for kept in header.into_iter().flatten() {
        let key = kept.split_once(':').map(|(k, _)| k.trim().to_lowercase());
        match fields.iter().position(|(k, _)| Some(*k) == key.as_deref()) {
            Some(at) => {
                let (key, value) = fields.remove(at);
                out += &format!("{key}: {value}\n");
            }
            None => out += &format!("{kept}\n"),
        }
    }
    for (key, value) in fields {
        out += &format!("{key}: {value}\n");
    }
    out += &format!("---\n{}\n", draft.prompt.trim());
    files::write(&path, &out).map_err(|e| format!("could not save {}: {e}", paths::tilde(&path)))
}

/// Every role with a file, by name of the file. Read each time: a new file is a new agent.
pub fn load() -> Vec<Role> {
    load_from(&folder())
}

fn load_from(folder: &Path) -> Vec<Role> {
    notes_in(folder).iter().map(|(path, text)| parse(text, path)).collect()
}

/// Those that work in a conversation, which may be with DeepSeek: there every agent runs on it.
fn ready(roles: &[Role], deepseek: bool) -> impl Iterator<Item = &Role> {
    roles.iter().filter(move |r| r.standing == Standing::Ready || deepseek && r.standing == Standing::Deepseek)
}

/// For Claude Code's `--agents`; none when no role can work.
pub fn team_agents(roles: &[Role], deepseek: bool) -> Option<Value> {
    let agent = |r: &Role| {
        let tools = CAN.iter().filter(|(word, _)| r.can.contains(word)).flat_map(|(_, tools)| *tools);
        let tools: Vec<_> = tools.collect();
        // Claude Code refuses an agent without a description.
        let description = if r.description.is_empty() { &r.name } else { &r.description };
        let model = if r.standing == Standing::Deepseek { "inherit" } else { &r.model };
        (r.id.clone(), json!({"description": description, "prompt": r.prompt, "tools": tools, "model": model}))
    };
    let all: Map<String, Value> = ready(roles, deepseek).map(agent).collect();
    (!all.is_empty()).then(|| all.into())
}

pub fn team_prompt(roles: &[Role], deepseek: bool) -> Option<String> {
    let names: Vec<&str> = ready(roles, deepseek).map(|r| r.id.as_str()).collect();
    if names.is_empty() {
        return None;
    }
    Some([
        &format!("Team: you coordinate, and may hand parts of a demand to agents ({}). They spend the user's plan much faster, so the default is to do the work yourself, with no agent. When the user names one of them, use it.", names.join(", ")),
        "Propose the team only when the demand has 2 or more parts, in different files, each with its own way to test it, and doing them all yourself would take clearly longer. Never for questions or small fixes. Parts that do not depend on each other go at the same time; the others in order.",
        &format!("Before starting any agent, show the plan (the parts, the role and the files of each, what stays in sequence) and wait for the user's yes. At most {MAX_TEAM} at the same time, and no file in two parts."),
        &format!("After the yes, keep the plan as tasks: TaskCreate for each part; TaskUpdate with `addBlockedBy` for what it needs and `owner` for its agent; `in_progress` when it starts, `completed` only when you checked its result. The description of each agent begins with the number of its task: `#2 Write the parser`. phx refuses an agent whose task waits for another, or that failed {MAX_ATTEMPTS} times: then go on with what can go on, or ask the user."),
        "Define what the parts share first (types, schema, routes), yourself. When they finish, run the whole project's checks and review the result before calling it done.",
        "If the user denies an agent, do that part yourself and do not ask again for this demand.",
    ]
    .join("\n"))
}

impl AgentRun {
    pub fn quiet(&self, now: i64) -> bool {
        self.status == RunStatus::Running && now - self.last_at >= QUIET_MS
    }
}

impl Tab {
    pub fn running_agents(&self) -> impl Iterator<Item = &AgentRun> {
        let teams = self.blocks.iter().filter_map(|b| if let Block::Team(t) = &**b { Some(t) } else { None });
        teams.flat_map(|t| &t.agents).filter(|a| a.status == RunStatus::Running)
    }

    /// Its process must not be restarted: it is answering, or agents live in it.
    pub fn working(&self) -> bool {
        self.busy || self.running_agents().next().is_some()
    }

    fn change_agents(&mut self, which: impl Fn(&AgentRun) -> bool, change: impl Fn(&mut AgentRun)) {
        for block in &mut self.blocks {
            if matches!(&**block, Block::Team(t) if t.agents.iter().any(&which))
                && let Block::Team(team) = Arc::make_mut(block)
            {
                team.agents.iter_mut().filter(|a| which(a)).for_each(&change);
            }
        }
    }

    pub(crate) fn team_event(&mut self, event: SessionEvent, now: i64) {
        match event {
            SessionEvent::AgentStarted { id, name, task, background } => {
                let known = |b: &Arc<Block>| matches!(&**b, Block::Team(t) if t.agents.iter().any(|a| a.id == id));
                if self.blocks.iter().any(known) {
                    // Resumed: the same agent works again.
                    return self.change_agents(
                        |a| a.id == id,
                        |a| {
                            a.status = RunStatus::Running;
                            a.background = background;
                            (a.started_at, a.last_at) = (now, now);
                            (a.ended_at, a.report) = (None, None);
                        },
                    );
                }
                let block_id = format!("team-{id}");
                let agent = AgentRun {
                    id,
                    name,
                    task,
                    background,
                    status: RunStatus::Running,
                    started_at: now,
                    last_at: now,
                    ended_at: None,
                    actions: 0,
                    log: vec![],
                    report: None,
                };
                // One block for what was started since the user's last message.
                let last = self.blocks.iter_mut().rev().find(|b| matches!(&***b, Block::Team(_) | Block::User(_)));
                match last.filter(|b| matches!(&***b, Block::Team(_))).map(Arc::make_mut) {
                    Some(Block::Team(team)) => team.agents.push(agent),
                    _ => self.push(Block::Team(TeamBlock { id: block_id, agents: vec![agent] })),
                }
            }
            SessionEvent::AgentProgress { id, doing, actions, .. } => self.change_agents(
                |a| a.id == id,
                |a| {
                    a.last_at = now;
                    a.actions = a.actions.max(actions);
                    a.log.push(AgentLog { at: now, text: doing.clone() });
                    a.log.drain(..a.log.len().saturating_sub(LOG_MAX));
                },
            ),
            SessionEvent::AgentBackground { id } => self.change_agents(|a| a.id == id, |a| a.background = true),
            // It is told twice: the state first, then the report.
            SessionEvent::AgentEnded { id, status, report, .. } => self.change_agents(
                |a| a.id == id,
                |a| {
                    a.status = RunStatus::Ended(status);
                    a.ended_at.get_or_insert(now);
                    if let Some(report) = &report {
                        a.report = Some(text::head(report, REPORT_MAX).into());
                    }
                },
            ),
            _ => {}
        }
    }

    /// Their process is gone, or (`foreground`) the turn that waited for them is over.
    pub(crate) fn stop_agents(&mut self, foreground: bool) {
        self.change_agents(
            |a| a.status == RunStatus::Running && !(foreground && a.background),
            |a| {
                a.status = RunStatus::Ended(AgentEnd::Stopped);
                a.ended_at = Some(now_ms());
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab::Sent;
    use crate::tab::tests::{delta, done, run, tab};

    fn start(id: &str, background: bool) -> SessionEvent {
        SessionEvent::AgentStarted { id: id.into(), name: format!("n-{id}"), task: "t".into(), background }
    }
    fn teams(tab: &Tab) -> Vec<&TeamBlock> {
        tab.blocks.iter().filter_map(|b| if let Block::Team(t) = &**b { Some(t) } else { None }).collect()
    }

    #[test]
    fn started_together_one_block_after_another_message_a_new_one() {
        let mut t = tab();
        run(&mut t, [start("1", true), delta("x", "x"), start("2", true)]);
        t.send(Sent { text: "more".into(), ..Sent::default() });
        run(&mut t, [start("3", true)]);
        assert_eq!(teams(&t).iter().map(|b| b.agents.len()).collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn the_end_of_the_turn_ends_only_the_ones_it_waited_for() {
        let mut t = tab();
        run(&mut t, [start("1", false), start("2", true), done(None)]);
        assert_eq!(teams(&t)[0].agents[0].status, RunStatus::Ended(AgentEnd::Stopped));
        assert!(!t.busy && t.working());
        run(&mut t, [SessionEvent::Exit { error: None }]);
        assert!(!t.working());
    }

    #[test]
    fn the_report_comes_after_the_state_and_the_first_end_counts() {
        let mut t = tab();
        let end = |report: Option<&str>| SessionEvent::AgentEnded {
            id: "1".into(),
            status: AgentEnd::Ok,
            report: report.map(Into::into),
            tokens: None,
        };
        t.team_event(start("1", true), 1);
        for n in 0..30 {
            t.team_event(
                SessionEvent::AgentProgress { id: "1".into(), doing: format!("step {n}"), actions: n, tokens: None },
                2,
            );
        }
        t.team_event(end(None), 3);
        t.team_event(end(Some("found it")), 9);
        let a = &teams(&t)[0].agents[0];
        assert_eq!((a.report.as_deref(), a.actions, a.log.len(), a.ended_at), (Some("found it"), 29, LOG_MAX, Some(3)));
        assert_eq!(a.log.last().unwrap().text, "step 29");
    }

    #[test]
    fn a_file_is_an_agent_and_the_ones_to_start_from_are_valid() {
        let dir = tempfile::tempdir().unwrap();
        for (id, text) in SEEDS {
            files::write(&dir.path().join(format!("{id}.md")), text).unwrap();
        }
        files::write(&dir.path().join("writer.md"), "Write well.").unwrap();
        files::write(&dir.path().join("zoff.md"), "---\nenabled: No\ncan: edit\n---\nx").unwrap();
        let roles = load_from(dir.path());
        assert_eq!(roles.len(), 8);
        assert!(roles[..6].iter().all(|r| !r.description.is_empty() && !r.prompt.is_empty() && r.name != r.id));
        let of = |standing| roles.iter().filter(|r| r.standing == standing).map(|r| r.id.as_str()).collect::<Vec<_>>();
        assert_eq!(of(Standing::Ready), ["architect", "developer", "reviewer", "writer"]);
        assert_eq!(of(Standing::Deepseek), ["debugger", "researcher", "tester"]);
        assert_eq!(roles[7].can, ["read", "edit"]);
        let agents = team_agents(&roles, false).unwrap();
        assert_eq!(agents.as_object().unwrap().len(), 4);
        assert_eq!(agents["architect"]["tools"], json!(["Read", "Grep", "Glob"]));
        assert_eq!(agents["developer"]["tools"], json!(["Read", "Grep", "Glob", "Edit", "Write", "Bash"]));
        assert_eq!(
            (&agents["writer"]["model"], &agents["writer"]["description"]),
            (&json!("inherit"), &json!("writer"))
        );
        let paid = team_agents(&roles, true).unwrap();
        assert_eq!((paid.as_object().unwrap().len(), &paid["debugger"]["model"]), (7, &json!("inherit")));
        assert!(team_prompt(&roles, false).unwrap().contains("(architect, developer, reviewer, writer)"));
        assert!(team_agents(&roles[7..], true).is_none() && team_prompt(&roles[7..], true).is_none());
    }

    #[test]
    fn a_form_changes_its_file_and_only_that() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("team");
        let new = Draft {
            id: None,
            name: "Revisão  \n rápida".into(),
            description: "says \"no\"".into(),
            model: "haiku".into(),
            can: vec!["test".into(), "fly".into()],
            minutes: 5,
            enabled: true,
            prompt: " Look.\n\n---\nTwice. ".into(),
        };
        save_in(&folder, &new).unwrap();
        assert!(save_in(&folder, &new).unwrap_err().contains("already"));
        let role = load_from(&folder).remove(0);
        assert_eq!((role.id.as_str(), role.name.as_str()), ("revisao-rapida", "Revisão rápida"));
        assert_eq!((role.description.as_str(), role.prompt.as_str()), ("says \"no\"", "Look.\n\n---\nTwice."));
        assert_eq!((role.can, role.minutes, role.standing), (vec!["read", "test"], 5, Standing::Ready));

        let file = folder.join("own.md");
        files::write(&file, "---\r\n# mine\r\ncolor: red\r\nmodel: opus\r\n---\r\nold").unwrap();
        let change = Draft { id: Some("own".into()), enabled: false, can: vec![], prompt: "new".into(), ..new.clone() };
        save_in(&folder, &change).unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "---\n# mine\ncolor: red\nmodel: haiku\nname: Revisão rápida\ndescription: \"says \"no\"\"\ncan: read\nminutes: 5\nenabled: no\n---\nnew\n"
        );
        files::write(&dir.path().join("out.md"), "x").unwrap();
        for (id, name, model) in [
            (Some("../out"), "a", "haiku"),
            (None, " ", "haiku"),
            (None, "!", "haiku"),
            (None, "b", "orchestrator"),
            (None, "b", "gpt"),
        ] {
            let bad = Draft { id: id.map(Into::into), name: name.into(), model: model.into(), ..new.clone() };
            assert!(save_in(&folder, &bad).is_err(), "{bad:?}");
        }
        assert_eq!(
            (load_from(&folder).len(), std::fs::read_to_string(dir.path().join("out.md")).unwrap()),
            (2, "x".into())
        );
    }
}
