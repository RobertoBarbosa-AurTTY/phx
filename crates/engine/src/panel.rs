//! The panel of logs under the chat: a container, a command, or the tests of the project.
use crate::flows::Waiter;
use crate::logs::{self, Logs};
use crate::{Engine, refs};
use phx_domain::state::{Block, Mode, Queued, Tone};
use phx_domain::test_runner as tests;
use std::path::Path;

impl Engine {
    /// `/logs <container>`, or `/logs <command>`.
    pub(crate) fn open_logs(&mut self, spec: String) {
        let tab = self.tab().id.clone();
        self.after(logs::containers(), move |e, running| {
            let Some(cwd) = e.at(&tab).map(|i| e.tabs[i].cwd.clone()) else { return };
            let target = match (spec.is_empty(), &running[..]) {
                (false, _) => spec,
                (true, [only]) => only.clone(),
                (true, []) => return e.info("no container running · use /logs <command>, e.g. /logs tail -f app.log"),
                (true, many) => {
                    let list = many.join(", ");
                    return e.info(format!(
                        "which container? {list} · use /logs <name> (or /logs <command>, e.g. /logs tail -f app.log)"
                    ));
                }
            };
            let container = running.contains(&target);
            e.follow(&target, container, false, &cwd);
        });
    }

    fn follow(&mut self, spec: &str, container: bool, tests: bool, cwd: &Path) {
        // Ids go on growing from one log to the next, so a front-end never takes a new line for an old one.
        let from = self.logs.as_ref().map_or(0, |l| l.next_id());
        let (log, mut events) = Logs::follow(spec, container, tests, cwd, from);
        let serial = log.serial();
        self.logs = Some(log);
        let me = self.me.clone();
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                let taken = me.get(move |e| match &mut e.logs {
                    Some(log) if log.serial() == serial => {
                        log.take(event);
                        true
                    }
                    _ => false,
                });
                // Waiting for each one is what slows down a program that shouts.
                if taken.await != Some(true) {
                    return;
                }
            }
        });
    }

    /// `/test <command>` runs it and keeps it for this folder; `/test` uses the one kept, or the project's own, or asks the
    /// model for a safe one; `/test new` asks again.
    pub(crate) fn open_tests(&mut self, arg: &str) {
        let cwd = self.tab().cwd.clone();
        if !arg.is_empty() {
            let kept = (arg != "new").then(|| arg.to_string());
            let done = tests::save(&cwd, kept);
            self.told("the test command", done);
        }
        let known = if arg == "new" { None } else { tests::saved(&cwd).or_else(|| tests::detect(&cwd)) };
        if let Some(command) = known {
            return self.follow(&command, false, true, &cwd);
        }
        if self.tab().mode == Mode::Chat {
            return self.error("to find the tests the agent needs tools: switch to AGENT and run /test again");
        }
        if self.tab().busy {
            return self.error("wait for the current answer to finish and run /test again");
        }
        let name = self.tab().name.clone();
        self.info(format!("{name}: no `test` task, the agent will look for the project's safe tests…"));
        self.send_and_wait(self.active, tests::discovery_prompt(&cwd), Waiter::Tests);
    }

    pub(crate) fn tests_found(&mut self, i: usize, ok: bool) {
        let said = self.tabs[i].blocks.iter().rev().find_map(|b| match &**b {
            Block::Text(t) => Some(t.text.clone()),
            _ => None,
        });
        let Some(command) = said.filter(|_| ok).and_then(|t| tests::command_in(&t)) else {
            return self.tabs[i].notice("the agent found no safe test command · use /test <command>", Tone::Error);
        };
        if tests::unsafe_deno(&command) {
            let why = format!("not run: the command allows network/write ({command}) · /test new asks again");
            return self.tabs[i].notice(why, Tone::Error);
        }
        let cwd = self.tabs[i].cwd.clone();
        let done = tests::save(&cwd, Some(command.clone()));
        self.told("the test command", done);
        let name = self.tabs[i].name.clone();
        self.tabs[i].notice(format!("test command saved for {name} (/test new searches again)"), Tone::Info);
        self.follow(&command, false, true, &cwd);
    }

    /// Hands an excerpt of the log to the model.
    fn hand_over(&mut self, intro: String, excerpt: &str, files: &str) {
        let named = refs::listed(excerpt, &self.tab().cwd);
        let files = if named.is_empty() { String::new() } else { format!("\n{files}: {}", named.join(", ")) };
        let message = Queued { text: format!("{intro}\n```\n{excerpt}\n```{files}"), ..Default::default() };
        if self.tab().busy {
            self.tab_mut().queue.push(message);
            return self.info("queued: it goes when the answer ends");
        }
        self.send(self.active, message, None);
    }

    pub(crate) fn fix_tests(&mut self) {
        let Some(log) = &self.logs else { return };
        let lines: Vec<&str> = log.lines.iter().map(|l| l.text.as_str()).collect();
        let (excerpt, spec, score) = (tests::failures(&lines), log.spec.clone(), self.score());
        if score.is_some_and(|s| s.fail == 0) {
            return self.info("no failing tests in the last run");
        }
        let count = score.map(|s| format!(" ({} of {})", s.fail, s.pass + s.fail)).unwrap_or_default();
        let intro = format!(
            "The tests of `{spec}` are failing{count}. Find the root cause of each failure and propose the fix; do not change a test to make it pass unless the test is wrong (say why)."
        );
        self.hand_over(intro, &excerpt, "Files mentioned");
    }

    /// The error at `line`, or the last one.
    pub(crate) fn investigate(&mut self, line: Option<usize>) {
        let Some(log) = &self.logs else { return };
        let Some(at) = line.or_else(|| log.last_error()) else {
            return self.info("no error in the log yet: click a line to choose what to investigate");
        };
        let (excerpt, spec) = (log.excerpt(at), log.spec.clone());
        let intro = format!(
            "Investigate this error from the `{spec}` log: find the root cause in the code (not just the symptom) and propose the fix."
        );
        self.hand_over(intro, &excerpt, "Files in the stack trace");
    }
}
