//! The engine from end to end, as a front-end uses it, against stand-ins for `claude` and `grok`.
//!
//! Each test runs again in a process of its own whose home is a temporary folder: nothing here can touch the user's files,
//! nor reach a real model (the only ones in its PATH are the stand-ins).
#![allow(clippy::unwrap_used, reason = "a test stops at the first thing that is wrong")]
use phx_engine::settings::Place;
use phx_engine::wire::{Ask, Patch};
use phx_engine::{Handle, start};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

const HOME: &str = "PHX_TEST_HOME";

fn sandboxed<F: Future<Output = ()>>(name: &str, test: impl FnOnce(PathBuf) -> F) {
    if let Some(home) = std::env::var_os(HOME) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        return runtime.block_on(test(home.into()));
    }
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let (bin, work) = (home.join("bin"), home.join("work"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    for name in ["claude", "grok"] {
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fake_{name}.py"));
        std::os::unix::fs::symlink(fake, bin.join(name)).unwrap();
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env(HOME, &home)
        .env("FAKE_LOG", home.join("fake.log"))
        .env("PHX_NO_NOTIFY", "1")
        .env("PHX_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

/// A front-end: the state it built from the patches.
struct Screen {
    phx: Handle,
    patches: UnboundedReceiver<Patch>,
    now: Value,
    blocks: Vec<Value>,
}

impl Screen {
    fn open(place: Place, folder: &Path) -> Self {
        let phx = start(place, Some(folder.into()));
        let patches = phx.connect("test".into());
        Self { phx, patches, now: json!({}), blocks: vec![] }
    }

    fn apply(&mut self, patch: &Patch) {
        let Value::Object(patch) = serde_json::to_value(patch).unwrap() else { panic!("a patch is an object") };
        for (part, value) in patch {
            if part != "blocks" {
                self.now[part] = value;
                continue;
            }
            self.blocks.truncate(value["length"].as_u64().unwrap() as usize);
            for set in value["set"].as_array().unwrap() {
                let at = set[0].as_u64().unwrap() as usize;
                if at == self.blocks.len() {
                    self.blocks.push(set[1].clone())
                } else {
                    self.blocks[at] = set[1].clone()
                }
            }
            for add in value["add"].as_array().unwrap() {
                let block = &mut self.blocks[add[0].as_u64().unwrap() as usize]["text"];
                *block = format!("{}{}", block.as_str().unwrap(), add[1].as_str().unwrap()).into();
            }
        }
    }

    async fn until(&mut self, what: &str, good: impl Fn(&Self) -> bool) {
        let wait = async {
            while !good(self) {
                let patch = self.patches.recv().await.expect("the engine is alive");
                self.apply(&patch);
            }
        };
        if tokio::time::timeout(Duration::from_secs(8), wait).await.is_err() {
            let blocks: Vec<String> = self.blocks.iter().map(Value::to_string).collect();
            panic!("never: {what}\n{}\n{}\n{}", self.now["tab"], self.now["overlay"], blocks.join("\n"));
        }
    }

    async fn try_ask(&self, ask: Value) -> Result<(), String> {
        self.phx.ask(serde_json::from_value::<Ask>(ask).unwrap()).await
    }

    async fn ask(&self, ask: Value) {
        self.try_ask(ask).await.unwrap();
    }

    fn tab(&self) -> Value {
        self.now["tab"]["id"].clone()
    }

    async fn say(&mut self, text: &str) {
        self.until("a tab", |s| s.now["tab"]["id"].is_string()).await;
        self.ask(json!({"do": "submit", "tab": self.tab(), "text": text})).await;
    }

    fn said(&self, kind: &str, text: &str) -> bool {
        self.blocks.iter().any(|b| b["kind"] == kind && b["text"].as_str().is_some_and(|t| t.contains(text)))
    }

    fn busy(&self) -> bool {
        self.now["tab"]["busy"] == true
    }

    async fn rest(&mut self) {
        self.until("the end of the turn", |s| !s.busy() && s.now["tab"]["queue"] == json!([])).await;
    }
}

fn log(home: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(home.join("fake.log")).unwrap_or_default();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn users(home: &Path) -> Vec<String> {
    log(home).iter().filter_map(|l| l["user"].as_str().map(Into::into)).collect()
}

#[test]
fn an_answer_is_shown_kept_and_found_again() {
    sandboxed("an_answer_is_shown_kept_and_found_again", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("hello").await;
        s.until("the answer", |s| !s.busy() && s.blocks.iter().any(|b| b["kind"] == "text")).await;
        assert!(s.said("user", "hello"));
        let session = s.now["tab"]["sessionId"].as_str().unwrap().to_string();
        let found = s.phx.conversations("hello".into()).await;
        assert_eq!(found.list.len(), 0, "a temporary folder is scratch: {found:?}");
        let blocks = s.blocks.len();
        s.phx.close().await;

        // The window opens it again, and goes on with the same session.
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.until("the conversation", |s| s.said("user", "hello")).await;
        assert_eq!((s.now["tab"]["sessionId"].as_str(), s.blocks.len()), (Some(session.as_str()), blocks));
        s.say("again").await;
        s.until("the second answer", |s| s.said("user", "again") && !s.busy()).await;
        let argv = log(&home).iter().rfind(|l| l["argv"].is_array()).unwrap()["argv"].to_string();
        assert!(argv.contains(&format!("\"--resume\",\"{session}\"")), "{argv}");
        s.phx.close().await;

        // The tabs of the terminal are its own.
        assert!(!home.join(".config/phoenix-a/config.json").exists());
        assert!(home.join(".config/phoenix-a/web.json").exists());
    });
}

#[test]
fn what_is_sent_meanwhile_waits_and_a_stop_holds_it() {
    sandboxed("what_is_sent_meanwhile_waits_and_a_stop_holds_it", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("one #forever").await;
        s.until("it streams", |s| s.said("text", "word5")).await;
        s.say("two").await;
        s.until("it waits", |s| s.now["tab"]["queue"][0]["text"] == "two").await;
        s.ask(json!({"do": "interrupt", "tab": s.tab()})).await;
        s.until("the stop", |s| !s.busy() && s.now["tab"]["held"] == true).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(users(&home), ["one #forever"]);
        s.ask(json!({"do": "resume", "tab": s.tab()})).await;
        s.until("the second goes", |s| s.said("user", "two") && !s.busy()).await;
        assert_eq!(users(&home), ["one #forever", "two"]);
        s.phx.close().await;
    });
}

#[test]
fn permission_is_asked_and_a_push_is_never_always_allowed() {
    sandboxed("permission_is_asked_and_a_push_is_never_always_allowed", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        for (text, choice, answer, danger) in [
            ("#perm", "deny", "denied", false),
            ("#push", "always", "allowed", true),
            ("#push", "deny", "denied", true),
        ] {
            s.say(text).await;
            s.until("the question", |s| s.now["tab"]["permission"].is_object()).await;
            let asked = s.now["tab"]["permission"].clone();
            assert_eq!(asked["danger"].is_string(), danger, "{asked}");
            s.ask(json!({"do": "permit", "tab": s.tab(), "requestId": asked["requestId"], "choice": choice})).await;
            s.until(answer, |s| !s.busy() && s.blocks.last().is_some_and(|b| b["text"] == answer)).await;
            assert!(
                s.try_ask(json!({"do": "permit", "tab": s.tab(), "requestId": asked["requestId"], "choice": "allow"}))
                    .await
                    .is_err()
            );
        }
        // One that is harmless is allowed from then on.
        s.say("#perm").await;
        s.until("the question", |s| s.now["tab"]["permission"].is_object()).await;
        let id = s.now["tab"]["permission"]["requestId"].clone();
        s.ask(json!({"do": "permit", "tab": s.tab(), "requestId": id, "choice": "always"})).await;
        s.rest().await;
        s.say("#perm again").await;
        s.until("no question", |s| s.said("user", "again") && !s.busy()).await;
        let given = log(&home).iter().filter_map(|l| l["permission"].as_str().map(String::from)).collect::<Vec<_>>();
        assert_eq!(given, ["deny", "allow", "deny", "allow", "allow"]);
        s.phx.close().await;
    });
}

#[test]
fn secrets_are_masked_before_they_leave() {
    sandboxed("secrets_are_masked_before_they_leave", |home| async move {
        std::fs::write(home.join("work/.env"), "DB_PASSWORD=correct-horse-battery\n").unwrap();
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("the password is correct-horse-battery").await;
        s.until("the notice", |s| s.said("notice", "masked before sending") && !s.busy()).await;
        s.ask(json!({"do": "submit", "tab": s.tab(), "text": "/secret TOKEN"})).await;
        s.until("the question", |s| s.now["overlay"]["secret"] == true).await;
        s.ask(json!({"do": "answer", "text": "s3cr3t-value"})).await;
        s.say("use it").await;
        s.until("the answer", |s| s.said("user", "use it") && !s.busy()).await;
        let sent = std::fs::read_to_string(home.join("fake.log")).unwrap();
        assert!(!sent.contains("correct-horse") && !sent.contains("s3cr3t"), "{sent}");
        assert!(users(&home)[1].contains("$TOKEN"));
        s.phx.close().await;
    });
}

#[test]
fn an_edited_message_takes_the_place_of_the_old_one() {
    sandboxed("an_edited_message_takes_the_place_of_the_old_one", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        for text in ["first", "second"] {
            s.say(text).await;
            s.until(text, |s| s.said("user", text) && !s.busy()).await;
        }
        let second = s.blocks.iter().find(|b| b["text"] == "second").unwrap()["id"].clone();
        s.ask(json!({"do": "submit", "tab": s.tab(), "text": "better", "editOf": second})).await;
        s.until("the new one", |s| s.said("user", "better") && !s.busy()).await;
        assert!(s.said("user", "first") && !s.said("user", "second"));
        let argv = log(&home).iter().rfind(|l| l["argv"].is_array()).unwrap()["argv"].to_string();
        assert!(argv.contains("--resume-session-at"), "{argv}");
        s.phx.close().await;
    });
}

#[test]
fn nothing_written_is_lost_when_the_model_cannot_answer() {
    sandboxed("nothing_written_is_lost_when_the_model_cannot_answer", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("/model deepseek-pro").await;
        s.until("the model", |s| s.now["tab"]["model"] == "deepseek-pro").await;
        s.say("long text").await;
        s.until("it is refused, and kept", |s| {
            s.said("notice", "needs your API key") && s.now["tab"]["queue"][0]["text"] == "long text"
        })
        .await;
        s.ask(json!({"do": "submit", "tab": s.tab(), "text": "/model sonnet"})).await;
        s.ask(json!({"do": "resume", "tab": s.tab()})).await;
        s.until("Claude answers it", |s| s.said("user", "long text") && !s.busy()).await;
        assert_eq!(users(&home), ["long text"]);
        s.phx.close().await;
    });
}

#[test]
fn questions_files_and_tickets() {
    sandboxed("questions_files_and_tickets", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("/quit").await;
        s.until("why not", |s| s.said("notice", "only for the terminal")).await;

        // A folder is made only when confirmed.
        let new = home.join("new");
        s.ask(json!({"do": "action", "id": "newtab"})).await;
        s.ask(json!({"do": "answer", "text": new})).await;
        s.until("the doubt", |s| s.now["overlay"]["error"].as_str().is_some_and(|e| e.contains("confirm again"))).await;
        assert!(!new.exists());
        s.ask(json!({"do": "answer", "text": new})).await;
        s.until("the tab", |s| s.now["tab"]["name"] == "new" && s.now["overlay"].is_null()).await;
        assert!(new.is_dir());

        // A ticket opens for its text, and its end goes with the next message.
        s.ask(json!({"do": "ticket", "id": 0, "to": "new"})).await;
        s.ask(json!({"do": "answer", "text": "Fix the login"})).await;
        s.until("its file", |s| s.now["overlay"]["kind"] == "file" && s.now["tickets"][0]["title"] == "Fix the login")
            .await;
        s.ask(json!({"do": "file", "what": "close", "text": ""})).await;
        s.ask(json!({"do": "ticket", "id": 1, "to": "done"})).await;
        s.ask(json!({"do": "answer", "text": "it was the cookie"})).await;
        s.until("done", |s| s.now["tickets"][0]["status"] == "done").await;
        s.ask(json!({"do": "close"})).await;
        s.say("next").await;
        s.until("the answer", |s| s.said("user", "next") && !s.busy()).await;
        assert!(users(&home)[0].contains("marked ticket #1") && users(&home)[0].contains("it was the cookie"));
        s.phx.close().await;
    });
}

#[test]
fn a_flow_asks_runs_and_hands_over_what_fails() {
    sandboxed("a_flow_asks_runs_and_hands_over_what_fails", |home| async move {
        let flows = home.join("work/.phx/flows");
        let folder = phx_domain::flows::folder();
        for dir in [&flows, &folder] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(
            folder.join("check.md"),
            "---\nname: Check\nwhen: manual\n---\n1. look at it\n2. $ test -f ok\n",
        )
        .unwrap();
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("/flows check").await;
        s.until("the failure", |s| s.blocks.iter().any(|b| b["kind"] == "flow" && b["state"] == "failed")).await;
        s.until("it was handed over", |s| s.said("user", "failed (exit code 1)") && !s.busy()).await;
        std::fs::write(home.join("work/ok"), "").unwrap();
        let card = s.blocks.iter().find(|b| b["kind"] == "flow").unwrap()["id"].as_str().unwrap().to_string();
        s.ask(json!({"do": "action", "id": format!("flow:run:{card}")})).await;
        s.until("the end", |s| s.blocks.iter().any(|b| b["kind"] == "flow" && b["state"] == "done")).await;
        // The step that was done is not done again.
        assert_eq!(users(&home).iter().filter(|u| u.contains("look at it")).count(), 1);
        s.phx.close().await;
    });
}

#[test]
fn an_unknown_command_goes_to_the_model_and_a_shell_one_runs_here() {
    sandboxed("an_unknown_command_goes_to_the_model_and_a_shell_one_runs_here", |home| async move {
        let mut s = Screen::open(Place::Terminal, &home.join("work"));
        s.say("!echo from-the-shell").await;
        s.until("its output", |s| {
            s.blocks.iter().any(|b| b["output"].as_str().is_some_and(|o| o.contains("from-the-shell")))
        })
        .await;
        s.say("/compact").await;
        s.until("the turn", |s| s.said("user", "/compact") && !s.busy()).await;
        assert!(users(&home)[0].contains("/compact"));
        s.say("/effort high").await;
        s.until("the setting", |s| s.now["app"]["effort"] == "high").await;
        s.phx.close().await;
        let config = std::fs::read_to_string(home.join(".config/phoenix-a/config.json")).unwrap();
        assert!(config.contains("\"high\"") && config.contains("tabSessions"), "{config}");
    });
}

/// Kind, agent and status of what was written down.
fn agent_lines(home: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(home.join(".local/state/phoenix-a/agentops.jsonl")).unwrap_or_default();
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let line = |l: &str| {
        let e: Value = serde_json::from_str(l).unwrap();
        [&e["kind"], &e["agent"], &e["status"]].map(word).join(" ").trim().to_string()
    };
    text.lines().map(line).collect()
}

#[test]
fn what_agents_do_is_written_down_as_it_happens() {
    sandboxed("what_agents_do_is_written_down_as_it_happens", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("#team mail a@b.com").await;
        s.until("the first to end", |s| s.now["app"]["agentEvents"] == 10 && !s.busy()).await;
        let first = [
            "registered developer",
            "registered Explore",
            "run",
            "started reader",
            "action reader",
            "started tester",
            "action tester",
            "ended reader ok",
            "ended  ok",
            "used",
        ];
        assert_eq!(agent_lines(&home), first);
        assert_eq!(s.now["app"]["agentEvents"], first.len());
        let seen = s.phx.agent_events().await;
        assert_eq!((seen.current.len(), seen.current[0].live.clone()), (1, vec!["tester".to_string()]));
        let run = serde_json::to_value(&seen.events[2]).unwrap();
        assert!(run["title"] == "#team mail ‹EMAIL›" && run["project"] == "work", "{run}");
        // The program does not say the model of an agent that is not of the team.
        assert_eq!(serde_json::to_value(&seen.events[3]).unwrap()["model"], Value::Null);
        let team: Vec<_> = seen.team.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(team, ["architect", "debugger", "developer", "researcher", "reviewer", "tester"]);
        // Closing ends its program, and it with it.
        s.phx.close().await;
        assert_eq!(agent_lines(&home)[first.len()..], ["ended tester stopped"]);
    });
}

#[test]
fn work_for_deepseek_waits_for_the_user_before_it_runs() {
    sandboxed("work_for_deepseek_waits_for_the_user_before_it_runs", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        for (choice, end) in [("allow", "ok"), ("deny", "stopped")] {
            let before = agent_lines(&home).len();
            // The agents are written down once.
            let new: &[&str] = if before == 0 { &["registered", "registered"] } else { &[] };
            s.say("#hand").await;
            s.until("the question", |s| s.now["tab"]["permission"].is_object()).await;
            let kinds = |home: &Path| -> Vec<String> {
                let lines = agent_lines(home).split_off(before);
                lines.iter().map(|l| l.split(' ').next().unwrap().to_string()).collect()
            };
            assert_eq!(kinds(&home), [new, &["run", "started", "waiting"]].concat());
            let id = s.now["tab"]["permission"]["requestId"].clone();
            s.ask(json!({"do": "permit", "tab": s.tab(), "requestId": id, "choice": choice})).await;
            s.rest().await;
            let resumed: &[&str] = if choice == "allow" { &["resumed"] } else { &[] };
            assert_eq!(
                kinds(&home),
                [new, &["run", "started", "waiting"], resumed, &["ended", "ended", "used"]].concat()
            );
            let lines = agent_lines(&home);
            assert!(lines[lines.len() - 3].ends_with(end) && lines[lines.len() - 2] == "ended  ok", "{lines:?}");
        }
    });
}

#[test]
fn an_agent_does_not_start_before_what_its_task_needs() {
    sandboxed("an_agent_does_not_start_before_what_its_task_needs", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("#plan").await;
        // The first try never reaches the user.
        s.until("the question", |s| s.now["tab"]["permission"].is_object()).await;
        let events = serde_json::to_value(s.phx.agent_events().await.events).unwrap();
        let of = |kind: &str| -> Vec<Value> {
            events.as_array().unwrap().iter().filter(|e| e["kind"] == kind).cloned().collect()
        };
        let held = of("held");
        assert_eq!((held.len(), &held[0]["task"]), (1, &json!("2")));
        assert!(held[0]["why"].as_str().unwrap().contains("waits for #1 write it"), "{held:?}");
        let tasks: Vec<_> =
            of("task").iter().map(|t| format!("{} {} {}", t["task"], t["status"], t["needs"])).collect();
        assert_eq!(
            tasks,
            [r#""1" "pending" []"#, r#""2" "pending" []"#, r#""2" "pending" ["1"]"#, r#""1" "completed" []"#]
        );
        let id = s.now["tab"]["permission"]["requestId"].clone();
        s.ask(json!({"do": "permit", "tab": s.tab(), "requestId": id, "choice": "allow"})).await;
        s.until("the end", |s| s.said("text", "first deny, then allow") && !s.busy()).await;
    });
}

#[test]
fn one_agent_is_stopped_and_the_conversation_goes_on() {
    sandboxed("one_agent_is_stopped_and_the_conversation_goes_on", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("#team").await;
        s.until("the first to end", |s| s.now["app"]["agentEvents"] == 10 && !s.busy()).await;
        assert!(s.try_ask(json!({"do": "stopagent", "id": "reader"})).await.is_err());
        s.ask(json!({"do": "stopagent", "id": "tester"})).await;
        s.until("its end", |s| s.now["app"]["agentEvents"].as_u64() > Some(10)).await;
        assert_eq!(agent_lines(&home)[10], "ended tester stopped");
        s.say("still there").await;
        s.until("the answer", |s| s.said("text", "answer: still there")).await;
        // The same program answered: stopping one did not end it.
        let log = std::fs::read_to_string(home.join("fake.log")).unwrap();
        assert_eq!(log.lines().filter(|l| l.contains("\"argv\"")).count(), 1);
    });
}

#[test]
fn a_new_file_is_a_new_agent_from_the_next_message() {
    sandboxed("a_new_file_is_a_new_agent_from_the_next_message", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("one").await;
        s.until("the answer", |s| s.said("text", "answer: one") && !s.busy()).await;
        let file = home.join(".config/phoenix-a/team/writer.md");
        std::fs::write(file, "---\ndescription: writes\nmodel: haiku\n---\nWrite.").unwrap();
        s.say("two").await;
        s.until("the next answer", |s| s.said("text", "answer: two") && !s.busy()).await;
        let log = std::fs::read_to_string(home.join("fake.log")).unwrap();
        let started: Vec<Value> =
            log.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["argv"].clone()).collect();
        let teams: Vec<Value> = started
            .iter()
            .filter_map(Value::as_array)
            .filter_map(|argv| argv.iter().skip_while(|a| *a != "--agents").nth(1))
            .map(|a| serde_json::from_str(a.as_str().unwrap()).unwrap())
            .collect();
        assert_eq!(teams.len(), 2);
        assert!(teams[0]["writer"].is_null() && teams[1]["writer"]["model"] == "haiku", "{teams:?}");
        assert!(teams[1]["developer"].is_object() && teams[1]["debugger"].is_null());
        s.say("#forever").await;
        // Two agents, and the start, the end and the use of the two answers before.
        s.until("its start", |s| s.busy() && s.now["app"]["agentEvents"] == 9).await;
        s.ask(json!({"do": "interrupt", "tab": s.tab()})).await;
        s.rest().await;
        assert_eq!(agent_lines(&home).iter().rfind(|l| l.starts_with("ended")).unwrap(), "ended  stopped");
        let draft = |id: Option<&str>, name: &str| {
            let draft = json!({"id": id, "name": name, "description": "d", "model": "sonnet", "can": ["edit"], "minutes": 9, "enabled": false, "prompt": "p"});
            serde_json::from_value(draft).unwrap()
        };
        let before = s.now["app"]["agentEvents"].as_u64().unwrap();
        s.phx.save_role(draft(Some("writer"), "Writer")).await.unwrap();
        s.phx.save_role(draft(None, "Second one")).await.unwrap();
        assert!(s.phx.save_role(draft(None, "Second one")).await.is_err());
        // The tabs read them again.
        s.until("the change", |s| s.now["app"]["agentEvents"] == before + 2).await;
        let team = serde_json::to_value(s.phx.agent_events().await.team).unwrap();
        let of = |id: &str| team.as_array().unwrap().iter().find(|r| r["id"] == id).unwrap().clone();
        assert_eq!((&of("writer")["name"], &of("second-one")["standing"]), (&json!("Writer"), &json!("off")));
    });
}

fn to_grok(home: &Path) -> Vec<String> {
    log(home).iter().filter_map(|l| l["grok_user"].as_str().map(Into::into)).collect()
}

fn teach(home: &Path, name: &str, scope: &str, text: &str) {
    let folder = home.join(".local/share/phoenix-a/rules");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{name}.md")), format!("---\nscope: {scope}\n---\n\n{text}\n")).unwrap();
}

#[test]
fn every_model_goes_on_from_where_the_other_stopped() {
    sandboxed("every_model_goes_on_from_where_the_other_stopped", |home| async move {
        teach(&home, "pull", "all", "PULL FIRST");
        let work = home.join("work");
        let mut s = Screen::open(Place::Window, &work);
        s.say("the blue door").await;
        s.until("Claude", |s| s.said("user", "the blue door") && !s.busy()).await;
        assert_eq!(users(&home), ["the blue door"], "the first conversation of a folder has nothing before it");

        // Claude to Grok: the conversation and the rules go along, once.
        s.say("/model grok").await;
        s.until("the model", |s| s.now["tab"]["model"] == "grok").await;
        for text in ["the red window", "the green roof"] {
            s.say(text).await;
            s.until(text, |s| s.said("user", text) && !s.busy()).await;
        }
        assert!(s.said("text", "grok answers"), "{:?}", s.blocks);
        let told = to_grok(&home);
        assert!(told[0].contains("User: the blue door") && told[0].contains("PULL FIRST"), "{}", told[0]);
        assert_eq!(told[1], "the green roof");

        // And back: Claude gets what was said with Grok, in its own message, so it stays when phx is opened again.
        s.say("/model sonnet").await;
        s.until("the model", |s| s.now["tab"]["model"] == "sonnet").await;
        s.say("the last step").await;
        s.until("Claude again", |s| s.said("user", "the last step") && !s.busy()).await;
        let last = users(&home).pop().unwrap();
        for said in ["User: the blue door", "User: the green roof", "Assistant: grok answers", "the last step"] {
            assert!(last.contains(said), "{said}: {last}");
        }
        let argv = log(&home).iter().rfind(|l| l["argv"].is_array()).unwrap()["argv"].to_string();
        assert!(argv.contains("PULL FIRST") && !argv.contains("the green roof\\n\\nAssistant"), "{argv}");
        assert!(!s.said("user", "goes on from here") && !s.said("user", "go on from here"));
        s.phx.close().await;
    });
}

#[test]
fn a_new_conversation_knows_the_one_before() {
    sandboxed("a_new_conversation_knows_the_one_before", |home| async move {
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("the blue door").await;
        s.until("the answer", |s| s.said("user", "the blue door") && !s.busy()).await;
        s.say("/clear").await;
        s.until("an empty one", |s| !s.said("user", "the blue door")).await;
        s.say("/model grok").await;
        s.until("the model", |s| s.now["tab"]["model"] == "grok").await;
        s.say("go on").await;
        s.until("Grok", |s| s.said("user", "go on") && !s.busy()).await;
        let told = to_grok(&home).pop().unwrap();
        assert!(told.contains("<previous-conversation>") && told.contains("User: the blue door"), "{told}");
        s.phx.close().await;
    });
}

#[test]
fn a_work_project_is_not_told_to_another_company() {
    sandboxed("a_work_project_is_not_told_to_another_company", |home| async move {
        teach(&home, "pull", "all", "PULL FIRST");
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("/work on").await;
        s.say("the blue door").await;
        s.until("the answer", |s| s.said("user", "the blue door") && !s.busy()).await;
        s.say("/model grok").await;
        s.until("it says so", |s| s.said("notice", "is not sent to this model")).await;
        s.say("go on").await;
        s.until("Grok", |s| s.said("user", "go on") && !s.busy()).await;
        let told = to_grok(&home).pop().unwrap();
        assert!(!told.contains("<conversation>") && told.contains("PULL FIRST"), "{told}");
        s.phx.close().await;
    });
}
