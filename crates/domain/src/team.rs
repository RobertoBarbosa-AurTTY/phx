//! The team: the roles the chat may hand work to, when that is worth it, and the agents as the chat shows them.
//! Agents spend the plan much faster than one conversation, so each one is asked for (`always_ask`).
use crate::session::{AgentEnd, SessionEvent};
use crate::state::{AgentLog, AgentRun, Block, RunStatus, Tab, TeamBlock};
use phx_base::{format::now_ms, text};
use serde_json::{Value, json};
use std::sync::Arc;

/// How many agents run at the same time.
pub const MAX_TEAM: usize = 3;
/// No new action for this long is worth a look. Not proof of a stall: a long test is quiet too.
pub const QUIET_MS: i64 = 90_000;
const LOG_MAX: usize = 20;
const REPORT_MAX: usize = 4000;

/// For Claude Code's `--agents`.
pub fn team_agents() -> Value {
    json!({
        "team-reader": {
            "description": "Cheap, read-only: finds where something is done, reads large files, summarizes logs and diffs.",
            "prompt": "You only read: never edit, create, delete or run a command that writes. Answer briefly, with facts as file:line. No diagnosis and no opinion.",
            "tools": ["Read", "Grep", "Glob"],
            "model": "haiku",
        },
        "team-executor": {
            "description": "Implements one well-specified part, in its own files, and proves it with a test.",
            "prompt": "Do only the part you were given. Touch only the files listed for you: others may be editing the rest right now. Run your test and finish with the files changed, the test result and any doubt. Never commit, push, delete or install.",
            "disallowedTools": ["Agent", "Task"],
            "model": "sonnet",
        },
        "team-reviewer": {
            "description": "Reads what the executors changed and looks for bugs and mismatches between the parts. Changes nothing.",
            "prompt": "Review the change against what was asked and against the other parts. Report only real defects, each with file:line and how it fails.",
            "tools": ["Read", "Grep", "Glob", "Bash"],
            "model": "inherit",
        },
    })
}

pub fn team_prompt() -> String {
    [
        "Team: you may hand parts of a demand to agents (team-reader, team-executor, team-reviewer). They spend the user's plan much faster, so the default is to do the work yourself, with no agent.",
        "Propose the team only when the demand has 2 or more independent parts, in different files, each with its own way to test it, and doing them one after another would take clearly longer. Never for questions, small fixes or parts that depend on each other.",
        &format!("Before starting any agent, show the plan (the parts, the role and the files of each, what stays in sequence) and wait for the user's yes. At most {MAX_TEAM} at the same time, and no file in two parts."),
        "Define what the parts share first (types, schema, routes), yourself. When they finish, run the whole project's checks and review the result before calling it done.",
        "If the user denies an agent, do that part yourself and do not ask again for this demand.",
    ]
    .join("\n")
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
            SessionEvent::AgentProgress { id, doing, actions } => self.change_agents(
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
            SessionEvent::AgentEnded { id, status, report } => self.change_agents(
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
        };
        t.team_event(start("1", true), 1);
        for n in 0..30 {
            t.team_event(SessionEvent::AgentProgress { id: "1".into(), doing: format!("step {n}"), actions: n }, 2);
        }
        t.team_event(end(None), 3);
        t.team_event(end(Some("found it")), 9);
        let a = &teams(&t)[0].agents[0];
        assert_eq!((a.report.as_deref(), a.actions, a.log.len(), a.ended_at), (Some("found it"), 29, LOG_MAX, Some(3)));
        assert_eq!(a.log.last().unwrap().text, "step 29");
    }
}
