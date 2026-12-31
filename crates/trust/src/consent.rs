//! The commands of a project that the user lets phx run by itself at the end of a piece of work. They run the code of the
//! project, so it is asked once for each one, and again when another appears.
use crate::Plan;
use phx_base::{files, paths};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

type Allowed = BTreeMap<PathBuf, BTreeSet<String>>;

fn file() -> PathBuf {
    paths::state().join("delivery.json")
}

fn load(file: &Path) -> Allowed {
    files::read_json(file).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

pub fn given(cwd: &Path, plan: &Plan) -> bool {
    given_in(&file(), cwd, plan)
}

pub fn give(cwd: &Path, plan: &Plan) -> io::Result<()> {
    give_in(&file(), cwd, plan)
}

fn given_in(file: &Path, cwd: &Path, plan: &Plan) -> bool {
    let allowed = load(file);
    let of_folder = allowed.get(cwd);
    plan.commands.iter().all(|c| of_folder.is_some_and(|known| known.contains(&c.shown())))
}

fn give_in(file: &Path, cwd: &Path, plan: &Plan) -> io::Result<()> {
    let mut allowed = load(file);
    allowed.entry(cwd.into()).or_default().extend(plan.commands.iter().map(crate::Planned::shown));
    files::write(file, serde_json::to_string_pretty(&allowed)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Planned, StageId};

    #[test]
    fn each_command_of_each_folder_is_allowed_by_itself() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("delivery.json");
        let plan = |lines: &[&str]| Plan {
            commands: lines
                .iter()
                .map(|l| Planned { stage: StageId::Tests, dir: String::new(), line: l.to_string() })
                .collect(),
            missing: vec![],
        };
        let (a, b) = (Path::new("/w/a"), Path::new("/w/b"));
        assert!(given_in(&file, a, &plan(&[])), "nothing to run needs no leave");
        assert!(!given_in(&file, a, &plan(&["npm test"])));
        give_in(&file, a, &plan(&["npm test"])).unwrap();
        assert!(given_in(&file, a, &plan(&["npm test"])));
        assert!(!given_in(&file, a, &plan(&["npm test", "make"])) && !given_in(&file, b, &plan(&["npm test"])));
    }
}
