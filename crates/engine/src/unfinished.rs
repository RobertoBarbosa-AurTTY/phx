//! Going on with agents that were cut short (`phx_domain::unfinished`). Claude Code keeps what each one knew with its
//! conversation, and an agent goes on when that conversation sends it a message: phx asks for exactly that, once the user
//! said which ones. It keeps the limits, because Claude Code does not hold back an agent that goes on.
use crate::agentops::provider;
use crate::{Engine, Refused};
use phx_base::format::now_ms;
use phx_domain::session::{AgentEnd, Input};
use phx_domain::state::{AgentRun, Block, Mode, Queued, RunStatus, Tab, Tone};
use phx_domain::tasks::{self, MAX_ATTEMPTS};
use phx_domain::team::{self, MAX_TEAM};
use phx_domain::unfinished::{self, Unfinished};
use phx_domain::{history, state};

/// The tool a conversation goes on with an agent with.
pub(crate) const SEND: &str = "SendMessage";

fn agent<'a>(tab: &'a Tab, id: &str) -> Option<&'a AgentRun> {
    let of = |b: &'a std::sync::Arc<Block>| if let Block::Team(t) = &**b { Some(&t.agents) } else { None };
    tab.blocks.iter().filter_map(of).flatten().find(|a| a.id == id)
}

fn count(n: usize) -> String {
    format!("{n} agent{}", if n == 1 { "" } else { "s" })
}

/// What the model is asked.
fn message(all: &[Unfinished]) -> String {
    let line = |a: &Unfinished| {
        let doing = if a.doing.is_empty() { String::new() } else { format!(" · was at: {}", a.doing) };
        let time = a.minutes.map_or(String::new(), |m| format!(" · worked {} of {m} min", a.worked_ms / 60_000));
        format!("- to: \"{}\" · {} · {}{doing}{time}", a.id, a.name, a.task)
    };
    [
        "[phx · resume agents] The user wants these agents of this conversation to go on. They were cut short when phx was closed, or when the conversation was stopped, and each still has all that it knew:".into(),
        all.iter().map(line).collect::<Vec<_>>().join("\n"),
        format!("Call {SEND} now, once for each of them, with exactly that id in `to`. Tell it to finish the same task, and that what it was doing when it was cut (a command, an edit) may be half done: it has to look at how the files are first. The user already allowed it."),
        "Do not start new agents in their place. If one cannot go on, tell the user why, and ask before giving its task to another. When they end, go on with your list of tasks as before: check what each one did.".into(),
    ]
    .join("\n\n")
}

impl Engine {
    /// Reads again who can go on, and says it in the conversation it is about.
    pub(crate) fn look_for_unfinished(&mut self) {
        let mut found = unfinished::all(now_ms());
        found.retain(|a| !self.watched.live.contains_key(&a.id) && !self.watched.asked.contains_key(&a.id));
        if found == self.watched.unfinished {
            return;
        }
        for tab in &mut self.tabs {
            let here = |a: &&Unfinished| Some(&a.session) == tab.session_id.as_ref();
            let new = |a: &Unfinished| !self.watched.unfinished.iter().any(|old| old.id == a.id);
            let all: Vec<&Unfinished> = found.iter().filter(here).collect();
            if all.iter().any(|a| new(a)) {
                let names: Vec<String> = all.iter().map(|a| a.title()).collect();
                let words = format!(
                    "{} cut short, and can go on: {} · /resume goes on, /resume drop forgets",
                    count(all.len()),
                    names.join(", ")
                );
                tab.notice(words, Tone::Info);
            }
        }
        self.watched.unfinished = found;
        self.watched.count += 1;
    }

    /// Those asked to go on that did not, once the conversation is done with the message.
    pub(crate) fn forget_asked(&mut self) {
        let tabs = &self.tabs;
        let waits = |id: &String| tabs.iter().any(|t| t.id == *id && (t.busy || !t.queue.is_empty()));
        let before = self.watched.asked.len();
        self.watched.asked.retain(|_, tab| waits(tab));
        if self.watched.asked.len() != before {
            self.look_for_unfinished();
        }
    }

    /// Goes on with these, in their conversation, which opens when it is not.
    pub(crate) fn resume_agents(&mut self, ids: &[String]) -> Result<(), Refused> {
        // Another phx may have taken one.
        self.look_for_unfinished();
        let known = &self.watched.unfinished;
        let chosen: Vec<Unfinished> = ids.iter().filter_map(|id| known.iter().find(|a| a.id == *id)).cloned().collect();
        let Some(first) = chosen.first().filter(|_| chosen.len() == ids.len()) else {
            return Err("This agent cannot go on: it already did, or its conversation is gone.".into());
        };
        let session = first.session.clone();
        if chosen.iter().any(|a| a.session != session) {
            return Err("These agents are of different conversations: resume those of one at a time.".into());
        }
        if let Some(a) = chosen.iter().find(|a| a.out_of_time()) {
            let minutes = a.minutes.unwrap_or_default();
            return Err(format!("{} already worked for its {minutes} minutes.", a.title()));
        }
        if !history::can_resume(&first.cwd, &session) {
            return Err("Claude Code no longer has the conversation of this agent.".into());
        }
        let open = |t: &Tab| t.session_id.as_ref() == Some(&session);
        if self.tabs.iter().any(|t| t.cwd == first.cwd && !open(t) && t.working()) {
            return Err("Another conversation is at work in the folder of this agent: wait for it, or stop it.".into());
        }
        if !open(self.tab()) {
            self.open_any(&session)?;
        }
        let tab = self.tab();
        if tab.mode == Mode::Chat {
            return Err("CHAT mode has no agents: /agent turns them on.".into());
        }
        // What it read does not go to another company because the model of the tab changed.
        if provider(tab.model_name()) != first.provider {
            return Err(format!("It worked with {}: choose a model of it first (/model).", first.provider));
        }
        let waiting = self.watched.asked.values().filter(|t| **t == tab.id).count();
        if tab.running_agents().count() + waiting + chosen.len() > MAX_TEAM {
            return Err(format!(
                "At most {MAX_TEAM} agents work at the same time: resume fewer, or wait for one to end."
            ));
        }
        let names: Vec<String> = chosen.iter().map(Unfinished::title).collect();
        let shown = format!("▶ Resume {}", names.join(", "));
        let id = tab.id.clone();
        self.watched.asked.extend(chosen.iter().map(|a| (a.id.clone(), id.clone())));
        self.watched.goes_on.insert(id, (shown.clone(), first.run.clone()));
        if self.tab().tasks.is_empty() {
            self.tab_mut().tasks = first.tasks.iter().cloned().map(state::Task::from).collect();
        }
        self.look_for_unfinished();
        self.submit(Queued { text: message(&chosen), display: Some(shown), ..Default::default() }, None)
    }

    pub(crate) fn drop_agents(&mut self, ids: &[String]) {
        for id in ids {
            let done = unfinished::forget(id);
            self.told("the unfinished agents", done);
        }
        self.look_for_unfinished();
    }

    /// `/resume`: those of the conversation in use, as many as may work.
    pub(crate) fn resume_command(&mut self, arg: &str) {
        // A stop that came right before may not have been settled.
        self.end_lost_agents();
        self.look_for_unfinished();
        let tab = self.tab();
        let here = self.watched.unfinished.iter().filter(|a| Some(&a.session) == tab.session_id.as_ref());
        let ids: Vec<String> = here.map(|a| a.id.clone()).collect();
        if ids.is_empty() {
            return self.info("no agent of this conversation was cut short");
        }
        match arg {
            "drop" => {
                self.drop_agents(&ids);
                self.info(format!("{} forgotten: what they did stays in the files", count(ids.len())));
            }
            "" => {
                let free = MAX_TEAM.saturating_sub(tab.running_agents().count()).max(1);
                if let Err(why) = self.resume_agents(&ids[..ids.len().min(free)]) {
                    self.error(why);
                }
            }
            _ => self.error("use /resume, or /resume drop"),
        }
    }

    /// Whether an agent may get this message of its conversation without asking the user: it works, it ended well, or the
    /// user just asked for it to go on. The others were stopped or failed, and starting one again spends the plan.
    pub(crate) fn may_go_on(&self, i: usize, input: &Input) -> bool {
        let Some(to) = input.get("to").and_then(|v| v.as_str()) else { return false };
        let good = |a: &AgentRun| matches!(a.status, RunStatus::Running | RunStatus::Ended(AgentEnd::Ok));
        self.watched.asked.contains_key(to) || agent(&self.tabs[i], to).is_some_and(good)
    }

    /// Why an agent may not go on now, for the model.
    pub(crate) fn hold_message(&self, i: usize, input: &Input) -> Option<String> {
        let to = input.get("to")?.as_str()?;
        let tab = &self.tabs[i];
        let running = tab.running_agents().filter(|a| a.id != to).count();
        if running >= MAX_TEAM && !tab.running_agents().any(|a| a.id == to) {
            return Some(format!(
                "{MAX_TEAM} agents are at work, the most there may be. Send it when one of them ends."
            ));
        }
        let live = self.watched.live.get(to).and_then(|l| l.run_and_task());
        let kept = || unfinished::get(to).and_then(|a| Some((a.run, tasks::number(&a.task)?)));
        let failed = self.watched.failed.get(&live.or_else(kept)?).copied().unwrap_or(0);
        (failed >= MAX_ATTEMPTS).then(|| {
            format!("Agents failed {failed} times at this task. Tell the user what failed and ask how to go on.")
        })
    }

    /// What is kept of an agent that began to work, or works again.
    pub(crate) fn keep_agent(&mut self, i: usize, id: &str, name: &str, task: &str) {
        let tab = &self.tabs[i];
        let Some(session) = tab.session_id.clone() else { return };
        let role = team::load().into_iter().find(|r| r.id == *name);
        let Some(live) = self.watched.live.get_mut(id) else { return };
        live.kept = Some(Unfinished {
            id: id.into(),
            session,
            cwd: tab.cwd.clone(),
            run: live.run.clone(),
            provider: provider(tab.model_name()).into(),
            name: name.into(),
            task: task.into(),
            doing: String::new(),
            actions: 0,
            worked_ms: 0,
            minutes: role.map(|r| r.minutes),
            failed: 0,
            tasks: vec![],
            live: true,
            at: now_ms(),
        });
        self.save_agent(id, true);
    }

    /// Writes an agent at work as it is now, or as it was when it was cut (`live`: no).
    fn save_agent(&mut self, id: &str, live: bool) {
        let Some(l) = self.watched.live.get(id) else { return };
        let Some(mut kept) = l.kept.clone() else { return };
        (kept.live, kept.at) = (live, now_ms());
        kept.worked_ms = u64::try_from(l.worked.as_millis()).unwrap_or(u64::MAX);
        kept.failed = l.run_and_task().and_then(|key| self.watched.failed.get(&key)).copied().unwrap_or(0);
        // The tab may be gone by now, or on another conversation: then the list is the last one that was seen.
        if let Some(tab) = self.tabs.iter().find(|t| t.id == l.tab && t.session_id.as_ref() == Some(&kept.session)) {
            kept.tasks = tab.tasks.iter().cloned().map(Into::into).collect();
        }
        let done = unfinished::save(&kept);
        if let Some(l) = self.watched.live.get_mut(id) {
            l.kept = Some(kept);
        }
        self.told("the unfinished agents", done);
    }

    /// So that not even a crash loses more than a moment of what they did.
    pub(crate) fn save_agents(&mut self) {
        let ids: Vec<String> = self.watched.live.keys().cloned().collect();
        for id in ids {
            self.save_agent(&id, true);
        }
        self.look_for_unfinished();
    }

    /// Before it leaves the ones at work. `cut`: nobody meant it to end.
    pub(crate) fn part_with_agent(&mut self, id: &str, cut: bool) {
        if self.watched.live.get(id).is_none_or(|l| l.kept.is_none()) {
            return;
        }
        if cut {
            self.save_agent(id, false);
        } else {
            let done = unfinished::forget(id);
            self.told("the unfinished agents", done);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_told_the_id_the_place_and_the_time() {
        let a = Unfinished {
            id: "a12".into(),
            session: "s".into(),
            cwd: "/w".into(),
            run: "r".into(),
            provider: "claude".into(),
            name: "tester".into(),
            task: "#2 test it".into(),
            doing: "Running tests".into(),
            actions: 3,
            worked_ms: 12 * 60_000,
            minutes: Some(30),
            failed: 0,
            tasks: vec![],
            live: false,
            at: 0,
        };
        let text = message(&[a]);
        assert!(
            text.contains("- to: \"a12\" · tester · #2 test it · was at: Running tests · worked 12 of 30 min"),
            "{text}"
        );
        assert!(text.contains(SEND) && !text.starts_with(['!', '/']), "{text}");
    }
}
