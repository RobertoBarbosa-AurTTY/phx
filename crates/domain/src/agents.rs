//! Custom agents: Markdown files whose text goes after Claude Code's system prompt. The header may have a name, a
//! description, a model and an effort.
use phx_base::{files, frontmatter, paths};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    /// The file name without `.md`: what `/agents <id>` takes.
    pub id: String,
    pub name: String,
    pub description: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub prompt: String,
    pub path: PathBuf,
    /// From the project's `.phoenix-a/agents`, not from the folder of the user.
    pub project: bool,
}

const SEEDS: [(&str, &str); 4] = [
    ("focus", include_str!("../seeds/focus.md")),
    ("analytical", include_str!("../seeds/analytical.md")),
    ("tutor", include_str!("../seeds/tutor.md")),
    ("secaudit", include_str!("../seeds/secaudit.md")),
];

pub fn folder() -> PathBuf {
    paths::config().join("agents")
}

/// The first time, the folder comes with a few to start from.
pub fn seed() -> io::Result<()> {
    let folder = folder();
    if folder.exists() {
        return Ok(());
    }
    SEEDS.iter().try_for_each(|(id, text)| files::write(&folder.join(format!("{id}.md")), text))
}

pub fn parse(text: &str, path: &Path, project: bool) -> Agent {
    let (mut meta, body) = frontmatter::read(text).unwrap_or((Default::default(), text));
    let mut take = |key: &str| meta.remove(key).filter(|v| !v.is_empty());
    let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    Agent {
        name: take("name").unwrap_or_else(|| id.clone()),
        id,
        description: take("description").unwrap_or_default(),
        model: take("model"),
        effort: take("effort"),
        prompt: body.trim().into(),
        path: path.into(),
        project,
    }
}

/// The `.md` files of a folder, by name.
pub(crate) fn notes_in(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
    paths.retain(|p| p.extension().is_some_and(|e| e == "md"));
    paths.sort();
    paths.into_iter().filter_map(|p| fs::read_to_string(&p).ok().map(|text| (p, text))).collect()
}

/// Those of the user and those of the project; with the same id, the project's wins.
pub fn load(cwd: &Path) -> Vec<Agent> {
    load_from(&folder(), cwd)
}

fn load_from(own: &Path, cwd: &Path) -> Vec<Agent> {
    let places = [(own.to_path_buf(), false), (cwd.join(".phoenix-a/agents"), true)];
    let all =
        places.iter().flat_map(|(dir, project)| notes_in(dir).into_iter().map(|(p, text)| parse(&text, &p, *project)));
    all.map(|a| (a.id.clone(), a)).collect::<BTreeMap<_, _>>().into_values().collect()
}

/// A name as a safe file name: lowercase, no accents, dashes. Empty when nothing is left.
pub fn slug(name: &str) -> String {
    let plain: String = name.nfd().filter(char::is_ascii).collect::<String>().to_lowercase();
    plain.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-")
}

/// A template to fill in, or the file that already has this name.
pub fn create(name: &str) -> io::Result<PathBuf> {
    let id = slug(name);
    if id.is_empty() {
        return Err(io::Error::other("the name needs letters or numbers"));
    }
    let path = folder().join(format!("{id}.md"));
    if !path.exists() {
        let mode = name.to_uppercase();
        files::write(
            &path,
            format!(
                "---\nname: {name}\ndescription: what this agent does, in one line\n# model: sonnet\n# effort: medium\n---\nYou are in {mode} mode.\n\n- Describe here how Claude should behave.\n"
            ),
        )?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_then_the_prompt() {
        let a = parse(
            "---\r\nName: \"My agent\"\r\nmodel: opus\r\n# effort: high\r\n---\r\nBe brief.\r\n",
            Path::new("/x/my.md"),
            true,
        );
        assert_eq!((a.id.as_str(), a.name.as_str(), a.model.as_deref()), ("my", "My agent", Some("opus")));
        assert_eq!((a.effort, a.prompt.as_str(), a.project), (None, "Be brief.", true));
        let plain = parse("Be brief.\n---\nstill prompt", Path::new("/x/plain.md"), false);
        assert_eq!((plain.name.as_str(), plain.prompt.as_str()), ("plain", "Be brief.\n---\nstill prompt"));
    }

    #[test]
    fn a_name_becomes_a_safe_file_name() {
        assert_eq!(["Revisão de Código!", "../../etc", "  ", "日本"].map(slug), ["revisao-de-codigo", "etc", "", ""]);
    }

    #[test]
    fn the_starter_agents_are_valid() {
        for (id, text) in SEEDS {
            let a = parse(text, &PathBuf::from(format!("{id}.md")), false);
            assert!(a.name != id && !a.description.is_empty() && !a.prompt.is_empty(), "{id}");
        }
    }

    #[test]
    fn the_projects_own_wins() {
        let dir = tempfile::tempdir().unwrap();
        let (own, theirs) = (dir.path().join("own"), dir.path().join(".phoenix-a/agents"));
        for (folder, name) in [(&own, "Mine"), (&theirs, "Project's")] {
            files::write(&folder.join("a.md"), format!("---\nname: {name}\n---\nx")).unwrap();
        }
        files::write(&own.join("b.md"), "x").unwrap();
        files::write(&own.join("notes.txt"), "not one").unwrap();
        let names: Vec<_> = load_from(&own, dir.path()).into_iter().map(|a| (a.name, a.project)).collect();
        assert_eq!(names, [("Project's".to_string(), true), ("b".into(), false)]);
    }
}
