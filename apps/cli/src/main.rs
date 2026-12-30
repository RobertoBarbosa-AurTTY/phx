//! phx in the terminal: the engine of `crates/engine`, drawn with text.
mod app;
mod clipboard;
mod editor;
mod focus;
mod icons;
mod images;
mod keys;
mod learning;
mod links;
mod mouse;
mod nvim;
mod overlays;
mod screen;
mod state;
mod terminal;
mod text;
mod theme;
mod view;

use anyhow::{Context, Result, bail, ensure};
use app::{App, Later};
use crossterm::event::{Event, EventStream, KeyEventKind};
use futures_util::StreamExt;
use nvim::Nvim;
use phx_base::{bspwm, paths, shell};
use phx_domain::state::Block;
use phx_engine::settings::Place;
use phx_engine::wire::{Ask, Patch};
use phx_pages::python::Part;
use state::State;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

const USAGE: &str = "usage: phx [folder] [--focus [--tui]]
       phx bench [--models sonnet,deepseek-flash,ollama:qwen3:4b] [--reps 5] [--tasks id,id]
       phx setup books|voice

  folder    opens it in a tab (the current one when there is none)
  --focus   phx-desktop in focus mode (bspwm only): usable only while it is the one window, in fullscreen
  --tui     with --focus, stays in the terminal
  bench     runs the fixed tasks of /learning on these models: it uses the plan, and DeepSeek is paid
  setup     installs the search in the books, or the voice of phx-desktop (Python 3.11 or later, large models)

F1 inside phx shows the shortcuts.";

/// The name of this front-end for the engine.
const CLIENT: &str = "terminal";
/// One step of what moves by itself.
const TICK: Duration = Duration::from_millis(120);

#[derive(Debug, Default, PartialEq)]
struct Args {
    folder: Option<String>,
    focus: bool,
    tui: bool,
}

/// None: it asked for the help.
fn read_args(args: &[String]) -> Result<Option<Args>> {
    let mut read = Args::default();
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--focus" | "--foco" => read.focus = true,
            "--tui" => read.tui = true,
            option if option.starts_with('-') => bail!("unknown option: {option}\n\n{USAGE}"),
            folder if read.folder.is_none() => read.folder = Some(folder.into()),
            _ => bail!("{USAGE}"),
        }
    }
    Ok(Some(read))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match &args[..] {
        // The models' programs start phx's tools this way.
        [mcp, name] if mcp == "mcp" => return phx_engine::mcp::main(name),
        [bench, options @ ..] if bench == "bench" => return measure(options),
        [setup, part] if setup == "setup" => return install(part),
        [audit, rest @ ..] if audit == "audit" => return scan(rest),
        [attack, rest @ ..] if attack == "attack" && !rest.is_empty() => return strike(rest),
        [version] if version == "--version" || version == "-V" => {
            println!("phx {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    finish(read_args(&args).and_then(start))
}

/// The optional parts written in Python.
fn install(part: &str) -> ExitCode {
    let part = match part {
        "books" => Part::Knowledge,
        "voice" => Part::Voice,
        _ => {
            eprintln!("phx: setup takes books or voice");
            return ExitCode::FAILURE;
        }
    };
    finish(phx_pages::setup::run(part))
}

/// The fixed tasks of the learning panel, on the models that are asked.
fn measure(options: &[String]) -> ExitCode {
    let run =
        async { learning::bench::run(&learning::bench::Options::read(options)?, |line| println!("{line}")).await };
    finish(tokio::runtime::Runtime::new().map_err(Into::into).and_then(|r| r.block_on(run)).map(drop))
}

/// Layer 1 of the security audit: the three read-only tools on a folder, as a readable report.
/// `phx audit <folder>` prints it; `--json` ends with one JSON object; `--ndjson` streams a JSON event per line.
fn scan(args: &[String]) -> ExitCode {
    let mode = if args.iter().any(|a| a == "--ndjson") {
        "ndjson"
    } else if args.iter().any(|a| a == "--json") {
        "json"
    } else {
        "text"
    };
    let here = std::env::current_dir().unwrap_or_default();
    let target = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map_or(here.clone(), |a| paths::resolve(&here, &paths::expand_home(a)));
    let run = async {
        match mode {
            "ndjson" => {
                phx_security::run_audit(&target, |e| println!("{}", serde_json::to_string(&e).unwrap_or_default()))
                    .await;
            }
            "json" => {
                let mut events = vec![];
                phx_security::run_audit(&target, |e| events.push(e)).await;
                println!("{}", serde_json::to_string_pretty(&events).unwrap_or_default());
            }
            _ => println!("{}", phx_security::audit_text(&target).await),
        }
        Ok(())
    };
    finish(tokio::runtime::Runtime::new().map_err(Into::into).and_then(|r| r.block_on(run)))
}

/// Layer 2 of the security audit: the live attacker against a RUNNING target. `phx attack <url>` prints a
/// readable report; `--json`/`--ndjson` give the events. The scope is locked by the network: a loopback URL
/// is your own copy and every attack runs; any other host needs `--authorized`, and a write/rce attack also
/// needs `--destructive`. "Blocked" is not "safe". `--id 'name|Cookie: s=…'` adds a session for IDOR testing.
fn strike(args: &[String]) -> ExitCode {
    use phx_security::{Scope, Target, mode_of};
    let mut identities = vec![];
    let mut consumed = std::collections::HashSet::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--id" && i + 1 < args.len() {
            consumed.insert(i);
            consumed.insert(i + 1);
            let raw = &args[i + 1];
            let (name, line) = raw.split_once('|').unwrap_or(("", raw.as_str()));
            if let Some((k, v)) = line.split_once(':') {
                let name =
                    if name.is_empty() { format!("id{}", identities.len() + 1) } else { name.trim().to_string() };
                identities.push(phx_security::attack::Identity {
                    name,
                    headers: std::collections::HashMap::from([(k.trim().to_string(), v.trim().to_string())]),
                });
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    let flag = |f: &str| args.iter().any(|a| a == f);
    let Some(raw) =
        args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && !consumed.contains(i)).map(|(_, a)| a)
    else {
        eprintln!("usage: phx attack <url> [--id 'name|Cookie: s=…'] [--authorized] [--destructive] [--json|--ndjson]");
        return ExitCode::FAILURE;
    };
    let with_scheme =
        if raw.starts_with("http://") || raw.starts_with("https://") { raw.clone() } else { format!("http://{raw}") };
    let Ok(url) = phx_security::attack::parse_url(&with_scheme) else {
        eprintln!("phx: not a valid URL: {raw}");
        return ExitCode::FAILURE;
    };
    let external = mode_of(&url.origin) == phx_security::Mode::Prod;
    let target = Target {
        base: url.origin.clone(),
        url: url.full,
        scope: Scope { targets: if external { vec![url.host_port] } else { vec![] }, authorized: flag("--authorized") },
        destructive: flag("--destructive"),
        identities,
    };
    let mode = if flag("--ndjson") {
        "ndjson"
    } else if flag("--json") {
        "json"
    } else {
        "text"
    };
    let run = async {
        let timeout = std::time::Duration::from_secs(15);
        match mode {
            "ndjson" => {
                let send = phx_security::attack::raw_sender(target.clone(), timeout);
                phx_security::run_attack(
                    &target,
                    &send,
                    |e| println!("{}", serde_json::to_string(&e).unwrap_or_default()),
                    3,
                    None,
                )
                .await;
            }
            "json" => {
                let send = phx_security::attack::raw_sender(target.clone(), timeout);
                let mut events = vec![];
                phx_security::run_attack(&target, &send, |e| events.push(e), 3, None).await;
                println!("{}", serde_json::to_string_pretty(&events).unwrap_or_default());
            }
            _ => println!("{}", phx_security::attack_text(&target, timeout).await),
        }
        Ok(())
    };
    finish(tokio::runtime::Runtime::new().map_err(Into::into).and_then(|r| r.block_on(run)))
}

fn finish(done: Result<()>) -> ExitCode {
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("phx: {why:#}");
            ExitCode::FAILURE
        }
    }
}

fn start(args: Option<Args>) -> Result<()> {
    let Some(args) = args else {
        println!("{USAGE}");
        return Ok(());
    };
    let here = std::env::current_dir().unwrap_or_else(|_| paths::home());
    let folder = args.folder.map_or(here.clone(), |f| paths::resolve(&here, &paths::expand_home(&f)));
    ensure!(folder.is_dir(), "not a directory: {}", folder.display());
    if args.focus && !args.tui {
        // The one installed beside this program, or in the PATH.
        let beside = Some(paths::program().with_file_name("phx-desktop")).filter(|p| p.exists());
        let desktop = beside.unwrap_or_else(|| "phx-desktop".into());
        let run = std::process::Command::new(desktop).arg("--focus").arg(folder).status();
        let status =
            run.context("focus mode opens phx-desktop, which is not installed (--tui stays in the terminal)")?;
        ensure!(status.success(), "phx-desktop ended with an error");
        return Ok(());
    }
    ensure!(std::io::stdin().is_terminal() && std::io::stdout().is_terminal(), "must run in an interactive terminal");
    let installed = std::env::split_paths(shell::path()).any(|dir| dir.join("claude").exists());
    ensure!(installed, "the `claude` command (Claude Code) was not found in PATH");
    tokio::runtime::Runtime::new()?.block_on(run(folder, args.focus))
}

async fn run(folder: PathBuf, focus: bool) -> Result<()> {
    let window = if focus { Some(focus::Window::enter().await?) } else { None };
    let engine = phx_engine::start(Place::Terminal, Some(folder));
    let mut patches = engine.connect(CLIENT.into());
    engine.tell(Ask::Focus { client: CLIENT.into(), on: true });
    let state = loop {
        let patch = patches.recv().await.context("the engine did not start")?;
        if let Some(state) = State::new(patch) {
            break state;
        }
    };
    let mut screen = terminal::Screen::open()?;
    let size = screen.terminal.size()?;
    let (later, work) = unbounded_channel();
    let mut app = App::new(engine, later.clone(), state, (size.width.into(), size.height.into()));
    if let Some((window, _)) = &window {
        app.lock = Some("verificando a tela…".into());
        let window = *window;
        tokio::spawn(async move {
            loop {
                let reason = window.lock().await;
                if later.send(Box::new(|app| app.lock = reason)).is_err() {
                    return;
                }
                tokio::time::sleep(bspwm::EVERY).await;
            }
        });
    }
    let done = live(&mut app, &mut screen, patches, work).await;
    drop(screen);
    app.engine.close().await;
    if app.restart {
        // The tabs are saved; focus mode is asked for again.
        let mut again = std::process::Command::new(paths::program());
        again.args(if focus { &["--focus", "--tui"][..] } else { &[] });
        return Err(std::os::unix::process::CommandExt::exec(&mut again)).context("could not start again");
    }
    done
}

async fn live(
    app: &mut App,
    screen: &mut terminal::Screen,
    mut patches: UnboundedReceiver<Patch>,
    mut work: UnboundedReceiver<Later>,
) -> Result<()> {
    let mut events = EventStream::new();
    let mut ticks = tokio::time::interval(TICK);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut ended = std::pin::pin!(terminated());
    while !app.quit {
        app.layout();
        screen.paint(app.theme.bg)?;
        screen.terminal.draw(|frame| app.screen.draw(frame.buffer_mut(), app.theme.bg))?;
        tokio::select! {
            event = events.next() => match event {
                Some(event) => on_event(app, event?),
                None => return Ok(()),
            },
            patch = patches.recv() => app.patch(patch.context("the engine stopped")?),
            Some(done) = work.recv() => done(app),
            _ = ticks.tick(), if app.animated() => app.tick += 1,
            () = &mut ended => return Ok(()),
        }
        if let Some(file) = app.nvim.take() {
            // Its reader would take part of what is typed there.
            drop(events);
            screen.release()?;
            let ran = in_nvim(app, &file, &mut work).await;
            screen.take()?;
            events = EventStream::new();
            if let Err(why) = ran {
                app.error(format!("{why:#}"));
            }
        }
    }
    Ok(())
}

fn on_event(app: &mut App, event: Event) {
    match event {
        Event::Key(key) if key.kind != KeyEventKind::Release => app.key(key),
        Event::Mouse(mouse) => app.mouse(mouse),
        Event::Paste(text) => app.pasted(&text),
        Event::Resize(cols, rows) => app.size = (cols.into(), rows.into()),
        Event::FocusGained => app.engine.tell(Ask::Focus { client: CLIENT.into(), on: true }),
        Event::FocusLost => app.engine.tell(Ask::Focus { client: CLIENT.into(), on: false }),
        Event::Key(_) => {}
    }
}

async fn in_nvim(app: &mut App, file: &str, work: &mut UnboundedReceiver<Later>) -> Result<()> {
    let last = app
        .state
        .blocks
        .iter()
        .rev()
        .find_map(|b| if let Block::Text(b) = &**b { Some(b.text.as_str()) } else { None });
    let mut nvim = Nvim::start(app.state.tab.cwd.as_ref(), file, last)?;
    loop {
        tokio::select! {
            ended = nvim.child.wait() => return ended.map(drop).context("nvim"),
            Some(done) = work.recv() => {
                done(app);
                nvim.lock(app.lock.as_deref()).await;
            }
        }
    }
}

/// The terminal was closed, or phx was asked to end.
async fn terminated() {
    use tokio::signal::unix::{SignalKind, signal};
    let (Ok(mut term), Ok(mut hup)) = (signal(SignalKind::terminate()), signal(SignalKind::hangup())) else {
        return std::future::pending().await;
    };
    tokio::select! { _ = term.recv() => {}, _ = hup.recv() => {} }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_arguments() {
        let read = |args: &[&str]| read_args(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(
            read(&["~/x", "--foco", "--tui"]).unwrap(),
            Some(Args { folder: Some("~/x".into()), focus: true, tui: true })
        );
        assert_eq!(read(&["--help"]).unwrap(), None);
        assert!(read(&["--wat"]).is_err() && read(&["a", "b"]).is_err());
    }
}
