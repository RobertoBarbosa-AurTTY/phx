//! Installs the optional parts (`phx setup books`, `phx setup voice`), each in a Python environment of its own. Safe to run
//! again: what is there already is kept.
use crate::library;
use crate::python::Part;
use anyhow::{Context, ensure};
use phx_base::paths;
use std::fs;
use std::process::Command;

macro_rules! package {
    ($($file:literal)*) => { [$(($file, include_str!(concat!("../../../python/knowledge/", $file)))),*] };
}
/// The Knowledge Engine, carried in the program.
const KNOWLEDGE: [(&str, &str); 14] = package!(
    "pyproject.toml" "phx_knowledge/__init__.py" "phx_knowledge/chunk.py" "phx_knowledge/cli.py"
    "phx_knowledge/config.py" "phx_knowledge/evaluate.py" "phx_knowledge/extract.py" "phx_knowledge/index.py"
    "phx_knowledge/models.py" "phx_knowledge/search.py" "phx_knowledge/server.py" "phx_knowledge/snapshot.py"
    "phx_knowledge/store.py" "phx_knowledge/tuning.py"
);
const VOICE: [&str; 3] = ["faster-whisper==1.2.*", "piper-tts>=1.9,<2", "edge-tts>=7"];

fn run_it(command: &mut Command, what: &str) -> anyhow::Result<()> {
    println!("{what}…");
    let status = command.current_dir(paths::home()).status().with_context(|| format!("{what}: could not start"))?;
    ensure!(status.success(), "{what}: it failed, see above");
    Ok(())
}

pub fn run(part: Part) -> anyhow::Result<()> {
    let python = part.python();
    if !part.installed() {
        let venv = python.parent().and_then(|bin| bin.parent()).context("no folder for it")?;
        let new = &mut Command::new("python3");
        run_it(new.args(["-m", "venv"]).arg(venv), "creating the Python environment")?;
    }
    let pip = || {
        let mut pip = Command::new(&python);
        pip.args(["-m", "pip", "install", "--quiet", "--disable-pip-version-check"]);
        pip
    };
    match part {
        Part::Knowledge => {
            let source = paths::data().join("knowledge-src");
            fs::create_dir_all(source.join("phx_knowledge"))?;
            for (name, text) in KNOWLEDGE {
                fs::write(source.join(name), text)?;
            }
            let installed = run_it(pip().arg(&source), "installing the search");
            fs::remove_dir_all(&source)?;
            installed?;
            fs::create_dir_all(library::folder())?;
            // The index made on another computer may have come with the books.
            for (command, what) in [("restore", "looking for an index beside the books"), ("index", "indexing")] {
                let mut engine = Command::new(&python);
                engine.args(["-m", "phx_knowledge.cli", command]).env("PHX_LIBRARY", library::folder());
                run_it(&mut engine, what)?;
            }
            println!("done: the books go in {}", library::folder().display());
        }
        Part::Voice => {
            run_it(pip().args(VOICE), "installing the voice")?;
            let mut download = Command::new(&python);
            download.args(["-I", "-c", include_str!("../../../python/voice.py"), "--download"]);
            run_it(&mut download, "downloading the models (about 550 MB)")?;
            println!("done: press the microphone in the chat of phx-desktop");
        }
    }
    Ok(())
}
