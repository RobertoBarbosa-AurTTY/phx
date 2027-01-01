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
        assert!(s.said("notice", "you stopped the answer here"), "a stop is never silent");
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
fn the_reviewer_answers_for_the_user_and_gives_back_what_it_cannot_judge() {
    sandboxed("the_reviewer_answers_for_the_user_and_gives_back_what_it_cannot_judge", |home| async move {
        let mut slow = json!({"verdict": "allow", "why": "too late"});
        slow["sleep"] = json!(3);
        write(
            &home,
            "reviews.json",
            json!([
                {"verdict": "allow", "why": "you asked for it"},
                {"verdict": "deny", "why": "nobody asked for a push"},
                {"verdict": "unsure", "why": "cannot tell"},
                slow,
            ]),
        );
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("/autoapprove on").await;
        for (text, answer, why) in [
            ("#push", "allowed", "you asked for it"),
            ("#push again", "denied", "nobody asked for a push"),
            ("#perm", "denied", "cannot tell"),
        ] {
            let before = s.blocks.len();
            s.say(text).await;
            s.until(answer, |s| {
                s.blocks.len() > before + 1 && !s.busy() && s.blocks.last().is_some_and(|b| b["text"] == answer)
            })
            .await;
            let tool = s.blocks.iter().rfind(|b| b["kind"] == "tool").unwrap();
            assert_eq!(tool["judged"], json!({"by": "Opus", "allowed": answer == "allowed", "why": why}));
        }
        let asked = reviews(&home);
        assert!(asked[1].contains("#push again") && asked[1].contains("changes git history"), "{}", asked[1]);

        // The user is faster than the reviewer, whose answer then changes nothing.
        s.say("#perm mine").await;
        s.until("it is being judged", |s| s.now["tab"]["permission"]["judging"] == true).await;
        let id = s.now["tab"]["permission"]["requestId"].clone();
        s.ask(json!({"do": "permit", "tab": s.tab(), "requestId": id, "choice": "deny"})).await;
        s.rest().await;

        // Nothing left in reviews.json: the reviewer is gone, and that is never a yes.
        while reviews(&home).len() < 4 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        write(&home, "reviews.json", json!([]));
        s.say("#perm alone").await;
        s.until("the question", |s| s.now["tab"]["permission"]["judging"] == false).await;
        assert!(s.said("notice", "the reviewer could not judge Bash"));
        let id = s.now["tab"]["permission"]["requestId"].clone();
        s.ask(json!({"do": "permit", "tab": s.tab(), "requestId": id, "choice": "allow"})).await;
        s.rest().await;
        let given = log(&home).iter().filter_map(|l| l["permission"].as_str().map(String::from)).collect::<Vec<_>>();
        assert_eq!(given, ["allow", "deny", "deny", "deny", "allow"]);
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
fn a_flow_that_came_with_the_project_runs_nothing_before_the_user_sees_it() {
    sandboxed("a_flow_that_came_with_the_project_runs_nothing_before_the_user_sees_it", |home| async move {
        // It has the name of one of the user, and takes its place.
        let (own, theirs) = (phx_domain::flows::folder(), home.join("work/.phoenix-a/flows"));
        for (dir, line) in [(&own, "$ touch mine"), (&theirs, "$ touch theirs")] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("check.md"), format!("---\nname: Check\nwhen: manual\n---\n- {line}\n")).unwrap();
        }
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("/flows check").await;
        s.until("the card", |s| s.blocks.iter().any(|b| b["kind"] == "flow")).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        // From the list of flows too.
        s.say("/flows").await;
        s.until("the list", |s| s.now["overlay"]["kind"] == "flows").await;
        s.ask(json!({"do": "action", "id": "flowrun:0"})).await;
        s.until("the second card", |s| s.blocks.iter().filter(|b| b["kind"] == "flow").count() == 2).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!home.join("work/theirs").exists(), "it ran by itself");
        let card = s.blocks.iter().find(|b| b["kind"] == "flow").unwrap().clone();
        assert!(card["state"] == "ask" && card["reason"].as_str().unwrap().contains("this project"), "{card}");
        assert_eq!(card["steps"][0]["text"], "touch theirs");
        s.ask(json!({"do": "action", "id": format!("flow:run:{}", card["id"].as_str().unwrap())})).await;
        s.until("the end", |s| s.blocks.iter().any(|b| b["kind"] == "flow" && b["state"] == "done")).await;
        assert!(home.join("work/theirs").exists() && !home.join("work/mine").exists());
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
        assert!(unfinished(&home).is_empty(), "the user meant it to end");
        s.say("still there").await;
        s.until("the answer", |s| s.said("text", "answer: still there")).await;
        // The same program answered: stopping one did not end it.
        let log = std::fs::read_to_string(home.join("fake.log")).unwrap();
        assert_eq!(log.lines().filter(|l| l.contains("\"argv\"")).count(), 1);
    });
}

/// The agents that phx keeps to go on with.
fn unfinished(home: &Path) -> Vec<Value> {
    let files = std::fs::read_dir(home.join(".local/state/phoenix-a/unfinished-agents"));
    let mut all: Vec<Value> = files
        .into_iter()
        .flatten()
        .map(|f| serde_json::from_slice(&std::fs::read(f.unwrap().path()).unwrap()).unwrap())
        .collect();
    all.sort_by_key(|a| a["id"].to_string());
    all
}

#[test]
fn an_agent_cut_by_closing_goes_on_when_the_user_says_so() {
    sandboxed("an_agent_cut_by_closing_goes_on_when_the_user_says_so", |home| async move {
        let work = home.join("work");
        let mut s = Screen::open(Place::Window, &work);
        s.say("#team mail a@b.com").await;
        s.until("the first to end", |s| s.now["app"]["agentEvents"] == 10 && !s.busy()).await;
        let kept = unfinished(&home);
        assert!(kept.len() == 1 && kept[0]["id"] == "tester" && kept[0]["live"] == true, "{kept:?}");
        s.phx.close().await;
        let kept = unfinished(&home).remove(0);
        assert!(kept["live"] == false && kept["doing"] == "Running tests" && kept["minutes"] == 30, "{kept}");
        assert!(!kept.to_string().contains("a@b.com"));

        // As if it had worked for 29 minutes, at a task of a list.
        let folder = home.join(".local/state/phoenix-a/unfinished-agents");
        let mut long = kept.clone();
        long["worked_ms"] = json!(29 * 60_000);
        long["tasks"] =
            json!([{"id": "1", "content": "test it", "status": "in_progress", "needs": [], "owner": "tester"}]);
        std::fs::write(folder.join("tester.json"), long.to_string()).unwrap();
        // And more agents than may work, and one that Claude Code did not keep.
        let session = kept["session"].as_str().unwrap();
        let project = work.to_string_lossy().replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        let agents = home.join(".claude/projects").join(project).join(session).join("subagents");
        for id in ["b", "c", "d", "lost"] {
            let mut more = kept.clone();
            more["id"] = json!(id);
            more["provider"] = json!(if id == "d" { "deepseek" } else { "claude" });
            std::fs::write(folder.join(format!("{id}.json")), more.to_string()).unwrap();
            if id != "lost" {
                std::fs::write(agents.join(format!("agent-{id}.jsonl")), "").unwrap();
            }
        }

        let mut s = Screen::open(Place::Window, &work);
        s.until("who can go on", |s| s.said("notice", "4 agents cut short, and can go on: ")).await;
        assert_eq!(s.phx.agent_events().await.unfinished.len(), 4);
        assert_eq!(users(&home).len(), 1, "nothing goes on by itself");
        let resume = |ids: &[&str]| json!({"do": "resumeagents", "ids": ids});
        let why = s.try_ask(resume(&["tester", "b", "c", "d"])).await.unwrap_err();
        assert!(why.contains("At most 3"), "{why}");
        assert!(s.try_ask(resume(&["d"])).await.unwrap_err().contains("worked with deepseek"));
        assert!(s.try_ask(resume(&["lost"])).await.is_err());
        s.ask(json!({"do": "dropagents", "ids": ["b", "c", "d"]})).await;
        assert_eq!(unfinished(&home).len(), 1);

        s.ask(resume(&["tester"])).await;
        assert!(s.try_ask(resume(&["tester"])).await.is_err(), "it was asked already");
        s.until("the end of the message", |s| s.said("text", "went on: tester allow") && !s.busy()).await;
        assert!(s.said("user", "▶ Resume tester (work of tester)"));
        assert_eq!(s.now["tab"]["tasks"][0]["content"], "test it");
        let seen = s.phx.agent_events().await;
        assert!(seen.unfinished.is_empty() && seen.current[0].live == ["tester"], "{:?}", seen.current);
        // The same request, with who it was: no other run, and the time goes on.
        let events = serde_json::to_value(&seen.events).unwrap();
        let of =
            |kind: &str| events.as_array().unwrap().iter().filter(|e| e["kind"] == kind).cloned().collect::<Vec<_>>();
        let started = of("started").pop().unwrap();
        assert!(of("run").len() == 1 && started["run"] == kept["run"] && started["name"] == "tester", "{started}");
        let again = unfinished(&home).remove(0);
        assert!(again["live"] == true && again["worked_ms"].as_u64() >= Some(29 * 60_000), "{again}");
        s.say("#endteam").await;
        s.until("its end", |s| s.blocks.iter().any(|b| b.to_string().contains("report of tester")) && !s.busy()).await;
        assert!(unfinished(&home).is_empty(), "one that ended has nothing to go on with");
        s.phx.close().await;
    });
}

#[test]
fn a_stopped_agent_goes_on_with_a_command_and_never_because_the_model_wants() {
    sandboxed("a_stopped_agent_goes_on_with_a_command_and_never_because_the_model_wants", |home| async move {
        let mut s = Screen::open(Place::Terminal, &home.join("work"));
        s.say("/resume").await;
        s.until("the answer", |s| s.said("notice", "no agent of this conversation was cut short")).await;
        s.say("#team").await;
        s.until("the first to end", |s| s.now["app"]["agentEvents"] == 10 && !s.busy()).await;
        s.ask(json!({"do": "interrupt", "tab": s.tab()})).await;
        s.until("who can go on", |s| s.said("notice", "1 agent cut short, and can go on: tester")).await;
        s.say("#poke").await;
        s.until("the question", |s| s.now["tab"]["permission"].is_object()).await;
        assert!(s.now["tab"]["permission"].to_string().contains("SendMessage"));
        let id = s.now["tab"]["permission"]["requestId"].clone();
        s.ask(json!({"do": "permit", "tab": s.tab(), "requestId": id, "choice": "deny"})).await;
        s.until("the end", |s| s.said("text", "went on: tester deny") && !s.busy()).await;
        s.say("/resume").await;
        s.until("it goes on", |s| s.said("text", "went on: tester allow") && !s.busy()).await;
        assert_eq!(unfinished(&home)[0]["live"], true);
        // It works: a message to it is not a new agent.
        s.say("#poke").await;
        s.until("the end", |s| users(&home).len() == 4 && !s.busy() && s.now["tab"]["permission"].is_null()).await;
        // Both at once: the engine takes them together, and the one just cut has to be known already.
        let (stop, drop) = tokio::join!(
            s.try_ask(json!({"do": "interrupt", "tab": s.tab()})),
            s.try_ask(json!({"do": "submit", "tab": s.tab(), "text": "/resume drop"}))
        );
        assert!(stop.is_ok() && drop.is_ok());
        s.until("it is forgotten", |s| s.said("notice", "1 agent forgotten")).await;
        assert!(unfinished(&home).is_empty());
        s.phx.close().await;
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

fn write(home: &Path, name: &str, value: Value) {
    std::fs::write(home.join(name), value.to_string()).unwrap();
}

fn cards(s: &Screen) -> Vec<(String, u64)> {
    let of = |b: &&Value| b["kind"] == "delivery";
    s.blocks.iter().filter(of).map(|b| (b["state"].as_str().unwrap().into(), b["round"].as_u64().unwrap())).collect()
}

fn last_card(s: &Screen) -> &Value {
    s.blocks.iter().rfind(|b| b["kind"] == "delivery").unwrap()
}

fn reviews(home: &Path) -> Vec<String> {
    log(home).iter().filter_map(|l| l["review"].as_str().map(String::from)).collect()
}

fn checks(home: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(home.join(".local/state/phoenix-a/codetrust.jsonl")).unwrap_or_default();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn item(asked: &str, state: &str, file: &str, quote: &str) -> Value {
    json!({"asked": asked, "state": state, "file": file, "quote": quote, "why": format!("why of {asked}")})
}

#[test]
fn a_work_goes_back_until_it_is_whole() {
    sandboxed("a_work_goes_back_until_it_is_whole", |home| async move {
        // A long one: a small one gets a shorter look.
        let page: String = (0..40).map(|n| format!("def part_{n}(): return {n}\n")).collect();
        write(
            &home,
            "turns.json",
            json!([
                {"files": {"list.py": page}, "tasks": {"list": "completed", "delete": "pending"}, "say": "The list is ready!"},
                {"tasks": {"list": "completed", "delete": "completed"}},
                {"files": {"delete.py": "def delete(id): return remove(id)\n"}},
            ]),
        );
        write(
            &home,
            "reviews.json",
            json!([
                {"items": [item("list", "delivered", "list.py", "def part_3(): return 3"), item("delete", "missing", "", "")], "problems": []},
                {"items": [item("list", "delivered", "list.py", "def part_3(): return 3"), item("delete", "delivered", "delete.py", "return remove(id)")], "problems": []},
            ]),
        );
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("a list with delete #work").await;
        s.until("the end", |s| cards(s).last().is_some_and(|c| c.0 == "done")).await;
        assert_eq!(cards(&s), [("back".into(), 1), ("back".into(), 2), ("done".into(), 3)]);

        let sent = users(&home);
        assert_eq!(sent.len(), 3, "{sent:?}");
        assert!(sent[1].contains("1 of 3]") && sent[1].contains("still open:\n- delete"), "{}", sent[1]);
        assert!(sent[2].contains("2 of 3]") && sent[2].contains("- [missing] delete: why of delete"), "{}", sent[2]);
        assert!(s.said("user", "phx sent the work back (2 of 3)") && !s.said("user", "Tasks of your plan"));

        // An open plan costs no reviewer. The second one is told what the first said, and what was answered.
        let asked = reviews(&home);
        assert_eq!(asked.len(), 2);
        assert!(asked[0].contains("a list with delete") && !asked[0].contains("The list is ready!"), "{}", asked[0]);
        assert!(
            asked[1].contains("[missing] delete")
                && asked[1].contains("def delete(id)") == asked[1].contains("diff --git")
        );
        let argv = log(&home).iter().find(|l| l["argv_review"].is_array()).unwrap()["argv_review"].to_string();
        assert!(argv.contains("\"opus\"") && argv.contains("Read,Grep,Glob") && argv.contains("--safe-mode"));

        // CodeTrust keeps every round, and nothing that did not run counts as passed.
        let kept = checks(&home);
        let changes = &kept[2]["stages"][0];
        assert_eq!(changes["how"], "compared with the folder as it was when the work began", "{changes}");
        let of = |c: &Value| (c["delivery"]["round"].as_u64().unwrap(), c["verdict"].as_str().unwrap().to_string());
        assert_eq!(
            kept.iter().map(of).collect::<Vec<_>>(),
            [(1, "rejected".into()), (2, "rejected".into()), (3, "incomplete".into())]
        );
        let card = s.blocks.iter().rfind(|b| b["kind"] == "delivery").unwrap();
        assert_eq!((card["check"].clone(), card["unsure"].clone()), (kept[2]["id"].clone(), json!(true)));
        // What phx sent back is not kept as something the user asked for.
        s.phx.close().await;
        let memory =
            std::process::Command::new("grep").args(["-r", "Pedido:", "."]).current_dir(&home).output().unwrap();
        let memory = String::from_utf8_lossy(&memory.stdout);
        assert!(memory.contains("a list with delete") && !memory.contains("sent the work back"), "{memory}");
    });
}

#[test]
fn a_model_that_never_finishes_is_told_to_the_user() {
    sandboxed("a_model_that_never_finishes_is_told_to_the_user", |home| async move {
        let lazy = json!({"files": {"a.py": "pass  # for now\n"}});
        write(&home, "turns.json", json!([lazy, lazy, lazy, lazy, {"files": {"a.py": "more\n"}}]));
        let missing = json!({"items": [item("it", "missing", "", "")], "problems": [
            {"title": "stub", "severity": "high", "file": "a.py", "quote": "pass  # for now", "why": "w"},
            {"title": "invented", "severity": "high", "file": "a.py", "quote": "not in the file", "why": "w"},
        ]});
        write(&home, "reviews.json", json!([missing, missing, missing, missing]));
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("do it #work").await;
        s.until("the end", |s| cards(s).last().is_some_and(|c| c.0 == "failed")).await;
        assert_eq!(cards(&s).len(), 4);
        assert_eq!(users(&home).len(), 4, "three times back, and no more");
        assert!(users(&home)[3].contains("stub (a.py:1)") && !users(&home)[3].contains("invented"));
        let lines = s.blocks.iter().rfind(|b| b["kind"] == "delivery").unwrap()["lines"].to_string();
        assert!(lines.contains("why of it") && lines.contains("\"mark\":\"note\""), "{lines}");

        // The reviewer is gone (nothing left in reviews.json): that is told, and never taken for a yes.
        s.say("and more #work").await;
        s.until("the end", |s| cards(s).last().is_some_and(|c| c.0 == "done")).await;
        let card = s.blocks.iter().rfind(|b| b["kind"] == "delivery").unwrap();
        assert!(card["unsure"] == true && card["lines"].to_string().contains("the reviewer could not work"), "{card}");
        s.phx.close().await;
    });
}

#[test]
fn a_work_outside_the_folder_of_the_tab_is_checked_where_it_was_done() {
    sandboxed("a_work_outside_the_folder_of_the_tab_is_checked_where_it_was_done", |home| async move {
        for name in ["one", "two", "read"] {
            let repo = home.join(name);
            std::fs::create_dir_all(&repo).unwrap();
            std::fs::write(repo.join("old.py"), "old\n").unwrap();
            let git = |args: &[&str]| std::process::Command::new("git").args(args).current_dir(&repo).output().unwrap();
            assert!(git(&["init", "-q"]).status.success());
            git(&["add", "."]);
            git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]);
        }
        // Of the user, from before: it is not of the work.
        std::fs::write(home.join("one/old.py"), "mine\n").unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let edit = |path: PathBuf| json!(["Edit", {"file_path": path, "old_string": "a", "new_string": "b"}]);
        let turn = json!({
            "calls": [["Bash", {"command": "cd one && ls; cat ~/read/old.py"}], edit(home.join("two/b.py")), edit(home.join("loose.txt"))],
            "files": {"one/a.py": "the_end = 1\n", "two/b.py": "the_end = 2\n", "loose.txt": "x\n"},
        });
        write(&home, "turns.json", json!([turn]));
        let good = |file: &str, quote: &str| json!({"items": [item("it", "delivered", file, quote)], "problems": []});
        write(&home, "reviews.json", json!([good("a.py", "the_end = 1"), good("b.py", "the_end = 2")]));
        let mut s = Screen::open(Place::Window, &home);
        s.say("both #work").await;
        s.until("both checks", |s| cards(s) == [("done".into(), 1), ("done".into(), 1)]).await;
        let kept: Vec<(Value, usize)> =
            checks(&home).iter().map(|c| (c["cwd"].clone(), c["files"].as_array().unwrap().len())).collect();
        assert_eq!(kept, [(json!(home.join("one")), 1), (json!(home.join("two")), 1)]);
        let titles: Vec<&str> =
            s.blocks.iter().filter(|b| b["kind"] == "delivery").map(|b| b["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["~/one · 1 of 1 delivered", "~/two · 1 of 1 delivered"]);
        assert!(reviews(&home)[0].contains("each is checked by itself: ~/two"));
        assert!(s.said("notice", "not verified · ~/loose.txt: it is in no git project"));
        s.phx.close().await;
    });
}

#[test]
fn a_question_a_stop_and_what_needs_the_user_do_not_go_back() {
    sandboxed("a_question_a_stop_and_what_needs_the_user_do_not_go_back", |home| async move {
        let good = json!({"items": [item("it", "delivered", "a.py", "the_end = 1")], "problems": []});
        write(
            &home,
            "turns.json",
            json!([
                {"tasks": {"one": "pending"}, "say": "This is the plan. May I start?"},
                {"files": {"a.py": "x = 1\n"}, "tasks": {"one": "in_progress"}, "say": "Half of it.\nBLOCKED: which color?"},
                {"files": {"a.py": "the_end = 1\n"}, "tasks": {"one": "completed"}},
                {"files": {"b.py": "the_end = 1\n"}},
                {"files": {"a.py": "the_end = 1\n#\n"}},
            ]),
        );
        let mut slow = good.clone();
        slow["sleep"] = json!(5);
        write(&home, "reviews.json", json!([good, slow, good]));
        let mut s = Screen::open(Place::Window, &home.join("work"));
        s.say("what is this?").await;
        s.until("an answer", |s| s.said("text", "answer:") && !s.busy()).await;
        s.say("do one #work").await;
        s.until("the plan", |s| s.said("text", "May I start?") && !s.busy()).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(cards(&s).is_empty(), "a question, and a plan that waits for a yes");
        s.say("yes #work").await;
        s.until("it waits", |s| cards(s) == [("waiting".into(), 1)]).await;
        assert_eq!(users(&home).len(), 3);
        s.say("blue #work").await;
        s.until("the end", |s| cards(s).last().is_some_and(|c| c.0 == "done")).await;
        let asked = reviews(&home).remove(0);
        // The yes, what it was a yes to, and what came after it.
        for part in ["yes #work\n\n(then the user wrote)\n\nblue #work", "User: do one #work", "May I start?"] {
            assert!(asked.contains(part), "{part}: {asked}");
        }

        // A message during the check: it stops, and both are checked together.
        s.say("another #work").await;
        s.until("the reviewer works", |s| {
            s.blocks.last().is_some_and(|b| b["title"].to_string().contains("comparing"))
        })
        .await;
        // The card is there before its program is.
        while reviews(&home).len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        s.say("and this #work").await;
        s.until("the end", |s| cards(s).len() == 4 && cards(s)[3].0 == "done").await;
        assert_eq!(cards(&s)[2].0, "stopped");
        assert!(reviews(&home)[2].contains("another #work\n\n(then the user wrote)\n\nand this #work"));

        s.say("/delivery off").await;
        s.say("#work").await;
        s.rest().await;
        s.phx.close().await;
    });
}

#[test]
fn the_commands_of_a_project_run_only_with_leave() {
    if !Path::new("/usr/bin/npm").exists() {
        return println!("NOT CHECKED: the leave to run the commands of a project (npm)");
    }
    sandboxed("the_commands_of_a_project_run_only_with_leave", |home| async move {
        let work = home.join("work");
        let package = |test: &str| {
            json!({"scripts": {"test": format!("node --test && true || true; echo ran >> ../ran; {test}")}}).to_string()
        };
        std::fs::write(work.join("package.json"), package("echo '# pass 1'")).unwrap();
        for args in
            [&["init", "-q"][..], &["add", "."], &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"]]
        {
            assert!(std::process::Command::new("git").args(args).current_dir(&work).output().unwrap().status.success());
        }
        let good = json!({"items": [item("it", "delivered", "a.js", "the_end = 1")], "problems": []});
        write(&home, "reviews.json", json!([good, good, good]));
        write(
            &home,
            "turns.json",
            json!([
                {"files": {"a.js": "the_end = 1\n"}},
                {"files": {"a.js": "the_end = 1;\n"}},
                {"files": {"a.js": "the_end = 1; \n", "package.json": package("exit 1")}},
                {"files": {"a.js": "the_end = 1;  \n", "package.json": package("echo '# pass 2'")}},
                {"files": {"a.js": "the_end = 1;   \n"}},
            ]),
        );
        let ran = || std::fs::read_to_string(home.join("ran")).unwrap_or_default().lines().count();
        let mut s = Screen::open(Place::Window, &work);
        // What it writes to tell that it ran is outside of the project.
        s.say("/isolation off").await;
        s.say("one #work").await;
        s.until("the question", |s| cards(s) == [("ask".into(), 1)]).await;
        let card = s.blocks.last().unwrap().clone();
        assert!(card["title"].as_str().unwrap().ends_with("They run not isolated."), "{card}");
        assert_eq!((card["commands"].clone(), ran()), (json!(["npm test"]), 0));
        let press = |what: &str, card: &Value| json!({"do": "action", "id": format!("delivery:{what}:{}", card["id"].as_str().unwrap())});
        s.ask(press("always", &card)).await;
        s.until("the end", |s| cards(s) == [("done".into(), 1)]).await;
        assert_eq!(ran(), 1);
        assert!(s.try_ask(press("run", &card)).await.is_err(), "it was answered");
        s.say("two #work").await;
        s.until("the end, without a question", |s| cards(s).len() == 2 && cards(s)[1].0 == "done").await;
        assert_eq!(ran(), 2);
        // The model changed what the command does: that one nobody allowed.
        s.say("three #work").await;
        s.until("the question", |s| cards(s).len() == 3 && cards(s)[2].0 == "ask").await;
        let card = s.blocks.last().unwrap().clone();
        assert!(card["title"].as_str().unwrap().contains("was changed in this work") && ran() == 2, "{card}");
        s.ask(press("skip", &card)).await;
        s.until("the end", |s| cards(s)[2].0 == "done").await;
        assert!(ran() == 2 && s.blocks.last().unwrap()["lines"].to_string().contains("you did not allow"));

        // With the reviewer nobody is asked, and it is told what is odd about the command.
        write(&home, "reviews.json", json!([{"verdict": "allow", "why": "only the tests"}, good]));
        s.say("/autoapprove on").await;
        s.say("four #work").await;
        s.until("the end, without a question", |s| cards(s).len() == 4 && cards(s)[3].0 == "done").await;
        assert!(ran() == 3 && s.said("notice", "Opus allowed the commands of the check: only the tests"));
        assert!(reviews(&home).iter().any(|r| r.contains("the command was changed in this same work")));
        assert!(last_card(&s)["lines"].to_string().contains("2 passed, 0 failed, 0 skipped · not isolated"));

        // Isolated, it does not reach the folder above. Where that is not possible, it does not run at all.
        write(&home, "reviews.json", json!([good]));
        s.say("/autoapprove off").await;
        s.say("/isolation on").await;
        s.say("five #work").await;
        s.until("the end", |s| cards(s).len() == 5 && cards(s)[4].0 == "done").await;
        let lines = last_card(&s)["lines"].to_string();
        assert!(
            ran() == 3 && (lines.contains("isolated, without network") || lines.contains("/isolation off")),
            "{lines}"
        );
        s.phx.close().await;
    });
}
