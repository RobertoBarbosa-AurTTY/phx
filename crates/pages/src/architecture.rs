//! The architecture of a project, in its `docs/`: `architecture.json` is what the page draws, the text made from it is what
//! the agents read, and `screens.json` holds the screens of the studio. The agent writes these files too.
use crate::{Problem, because};
use phx_base::{files, paths};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const GENERATED: &str = "docs/architecture.generated.md";

/// What the model is told in a project that has one. `CLAUDE.md` is not here: the agents read it by themselves.
pub fn prompt(cwd: &Path) -> Option<String> {
    let mut said = Vec::new();
    let written: Vec<_> = ["docs/PRD.md", "docs/SPEC.md"].into_iter().filter(|f| cwd.join(f).exists()).collect();
    if !written.is_empty() {
        said.push(format!(
            "The user wrote what this project must do in {}. Read it before you plan, write or change code, and follow it.",
            written.join(" and ")
        ));
    }
    if cwd.join(GENERATED).exists() {
        said.push(format!(
            "The user decided the architecture of this project in {GENERATED}. Read it before you plan, write or change code, and follow it: what is under \"Rules\" in a part is binding whenever you work on that part. Ask the user about what it marks as \"to decide\" when your work depends on it, and before going against it. It is made from docs/architecture.json: to change the architecture, follow the user's request there, never in the generated file."
        ));
    }
    (!said.is_empty()).then(|| said.join("\n\n"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Name {
    Architecture,
    Screens,
    Prd,
    Spec,
    /// `CLAUDE.md`, in the root of the project: where the agents look for it.
    Rules,
}

impl Name {
    fn file(self, project: &Path) -> PathBuf {
        let docs = project.join("docs");
        match self {
            Self::Architecture => docs.join("architecture.json"),
            Self::Prd => docs.join("PRD.md"),
            Self::Spec => docs.join("SPEC.md"),
            Self::Rules => project.join("CLAUDE.md"),
            Self::Screens => {
                // Screens made before 2026-12-27 are in telas.json, and stay there.
                let (new, old) = (docs.join("screens.json"), docs.join("telas.json"));
                if !new.exists() && old.exists() { old } else { new }
            }
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct File {
    pub text: String,
    /// 0: it does not exist yet.
    pub mtime: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Files {
    pub architecture: File,
    pub screens: File,
    pub prd: File,
    pub spec: File,
    pub rules: File,
}

#[derive(Clone, Debug, Serialize)]
pub struct Project {
    pub files: Files,
    pub dir: PathBuf,
    /// It is the user's home, where no project should be made.
    pub home: bool,
    /// The folder with the guide and the checker the agent uses.
    pub tools: PathBuf,
}

fn mtime(file: &Path) -> f64 {
    let time = fs::metadata(file).and_then(|m| m.modified()).ok();
    time.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

pub fn read(project: &Path, tools: PathBuf) -> Result<Project, Problem> {
    let file = |name: Name| -> io::Result<File> {
        let path = name.file(project);
        let mtime = mtime(&path);
        let text = if mtime == 0.0 { String::new() } else { fs::read_to_string(path)? };
        Ok(File { text, mtime })
    };
    let all = || {
        Ok(Files {
            architecture: file(Name::Architecture)?,
            screens: file(Name::Screens)?,
            prd: file(Name::Prd)?,
            spec: file(Name::Spec)?,
            rules: file(Name::Rules)?,
        })
    };
    let files = all().map_err(because::<io::Error>("Could not read the files of the project."))?;
    Ok(Project { files, dir: project.into(), home: project == paths::home(), tools })
}

/// Saves one, unless it changed on the disk since it was read; returns its new time. `generated`: the text for the agents.
pub fn save(project: &Path, name: Name, text: &str, seen: f64, generated: Option<&str>) -> Result<f64, Problem> {
    let path = name.file(project);
    if (mtime(&path) - seen).abs() > 0.5 {
        return Err("The file changed on disk after you opened it.".into());
    }
    let write = || {
        files::write(&path, text)?;
        generated.map_or(Ok(()), |text| files::write(&project.join(GENERATED), text))
    };
    write().map_err(because("Could not save."))?;
    Ok(mtime(&path))
}

/// `~/projetos/<name>`, made if it is not there.
pub fn new_folder(name: &str) -> Result<PathBuf, Problem> {
    let slug = phx_domain::agents::slug(&name.chars().take(60).collect::<String>());
    if slug.is_empty() {
        return Err("Give the project a name.".into());
    }
    let dir = paths::home().join("projetos").join(slug);
    fs::create_dir_all(&dir).map_err(because("Could not make the folder."))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_saves_over_what_the_agent_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let first = save(dir.path(), Name::Architecture, "{}", 0.0, Some("# text")).unwrap();
        assert!(prompt(dir.path()).is_some());
        assert!(save(dir.path(), Name::Architecture, "mine", 0.0, None).is_err());
        assert!(save(dir.path(), Name::Architecture, "{\"a\":1}", first, None).is_ok());
        fs::write(dir.path().join("docs/telas.json"), "old").unwrap();
        let project = read(dir.path(), PathBuf::new()).unwrap();
        assert_eq!(
            (project.files.architecture.text.as_str(), project.files.screens.text.as_str()),
            ("{\"a\":1}", "old")
        );
    }

    #[test]
    fn the_documents_of_the_user_reach_the_agents() {
        let dir = tempfile::tempdir().unwrap();
        assert!(prompt(dir.path()).is_none());
        save(dir.path(), Name::Prd, "book in a minute", 0.0, None).unwrap();
        save(dir.path(), Name::Rules, "no ORM", 0.0, None).unwrap();
        let said = prompt(dir.path()).unwrap();
        assert!(said.contains("docs/PRD.md") && !said.contains("SPEC.md"));
        assert_eq!(fs::read_to_string(dir.path().join("CLAUDE.md")).unwrap(), "no ORM");
        let files = read(dir.path(), PathBuf::new()).unwrap().files;
        assert_eq!(
            (files.prd.text.as_str(), files.spec.mtime, files.rules.text.as_str()),
            ("book in a minute", 0.0, "no ORM")
        );
    }
}
