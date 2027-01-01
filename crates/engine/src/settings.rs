//! The settings, shared by the terminal and the window; and the tabs, which each front-end keeps for itself. Files are changed key by key: another phx may be open, and older versions keep more there.
use phx_base::{files, paths};
use phx_domain::model::ORCHESTRATOR;
use phx_domain::session::PlanLimits;
use phx_trust::Isolation;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

pub const EFFORTS: [&str; 3] = ["low", "medium", "high"];

/// Which front-end this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Terminal,
    Window,
}

impl Place {
    fn file(self) -> PathBuf {
        paths::config().join(match self {
            Self::Terminal => "config.json",
            Self::Window => "web.json",
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: String,
    /// What a new tab opens on.
    pub model: String,
    pub effort: String,
    /// The id of the agent in use.
    pub agent: Option<String>,
    pub details: bool,
    /// Mask secrets and personal data.
    pub redact: bool,
    pub tickets: bool,
    /// Cut old tool outputs on the free model.
    pub prune: bool,
    /// Check each piece of work when the model says it is done.
    pub delivery: bool,
    /// The reviewer answers what the agents ask leave for.
    pub autoapprove: bool,
    /// How the commands that check a project run.
    pub isolation: Isolation,
}

impl Settings {
    /// Names as in `config.json`.
    fn values(&self) -> [(&'static str, Value); 11] {
        [
            ("theme", json!(self.theme)),
            ("model", json!(self.model)),
            ("effort", json!(self.effort)),
            ("agent", json!(self.agent)),
            ("details", json!(self.details)),
            ("redact", json!(self.redact)),
            ("tickets", json!(self.tickets)),
            ("prune", json!(self.prune)),
            ("delivery", json!(self.delivery)),
            ("autoapprove", json!(self.autoapprove)),
            ("isolation", json!(self.isolation)),
        ]
    }

    fn read(from: &Map<String, Value>) -> Self {
        fn get<T: DeserializeOwned>(from: &Map<String, Value>, key: &str) -> Option<T> {
            serde_json::from_value(from.get(key)?.clone()).ok()
        }
        let known = |m: &String| phx_domain::model::is_known(m);
        Self {
            theme: get(from, "theme").unwrap_or_else(|| "onyx".into()),
            model: get(from, "model").filter(known).unwrap_or_else(|| ORCHESTRATOR.into()),
            effort: get(from, "effort")
                .filter(|e: &String| EFFORTS.contains(&e.as_str()))
                .unwrap_or_else(|| "low".into()),
            agent: get(from, "agent"),
            details: get(from, "details").unwrap_or(false),
            redact: get(from, "redact").unwrap_or(true),
            tickets: get(from, "tickets").unwrap_or(true),
            prune: get(from, "prune").unwrap_or(true),
            delivery: get(from, "delivery").unwrap_or(true),
            autoapprove: get(from, "autoapprove").unwrap_or(false),
            isolation: get(from, "isolation").unwrap_or_default(),
        }
    }

    pub fn load() -> Self {
        Self::read(&read(&Place::Terminal.file()).unwrap_or_default())
    }

    /// Writes what is not as in `before`.
    pub fn save(&self, before: &Self) -> io::Result<()> {
        let pairs = self.values().into_iter().zip(before.values());
        change(&Place::Terminal.file(), pairs.filter(|(new, old)| new != old).map(|(new, _)| new))
    }
}

fn read(file: &Path) -> Option<Map<String, Value>> {
    match files::read_json(file)? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn change<'a>(file: &Path, values: impl Iterator<Item = (&'a str, Value)>) -> io::Result<()> {
    let mut values = values.peekable();
    if values.peek().is_none() {
        return Ok(());
    }
    let all = read(file);
    if all.is_none() && file.exists() {
        return Err(io::Error::other(format!("{} is not JSON: fix or remove it", paths::tilde(file))));
    }
    let mut all = all.unwrap_or_default();
    for (key, value) in values {
        if value.is_null() { drop(all.remove(key)) } else { drop(all.insert(key.into(), value)) }
    }
    files::write(file, serde_json::to_vec_pretty(&all)?)
}

/// Whether the terminal shows its side panel.
pub fn sidebar() -> bool {
    read(&Place::Terminal.file()).and_then(|all| all.get("sidebar")?.as_bool()).unwrap_or(true)
}

pub fn save_sidebar(shown: bool) -> io::Result<()> {
    change(&Place::Terminal.file(), [("sidebar", json!(shown))].into_iter())
}

/// What a front-end finds again when it opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Left {
    pub tabs: Vec<PathBuf>,
    pub models: BTreeMap<String, String>,
    pub sessions: BTreeMap<String, String>,
    pub commands: Vec<String>,
    pub limits: Option<PlanLimits>,
}

impl Left {
    pub fn load(place: Place) -> Self {
        let from = read(&place.file()).unwrap_or_default();
        fn get<T: DeserializeOwned + Default>(from: &Map<String, Value>, key: &str) -> T {
            from.get(key).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
        }
        Self {
            tabs: get(&from, "tabs"),
            models: get(&from, "tabModels"),
            sessions: get(&from, "tabSessions"),
            commands: get(&from, "commands"),
            limits: get(&from, "limits"),
        }
    }

    pub fn save(&self, place: Place) -> io::Result<()> {
        let values = [
            ("tabs", json!(self.tabs)),
            ("tabModels", json!(self.models)),
            ("tabSessions", json!(self.sessions)),
            ("commands", json!(self.commands)),
            ("limits", json!(self.limits)),
        ];
        change(&place.file(), values.into_iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_only_its_keys_and_never_a_broken_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.json");
        std::fs::write(&file, r#"{"mine": 1, "agent": "tutor"}"#).unwrap();
        change(&file, [("effort", json!("high")), ("agent", Value::Null)].into_iter()).unwrap();
        assert_eq!(files::read_json(&file).unwrap(), json!({"mine": 1, "effort": "high"}));
        std::fs::write(&file, "{oops").unwrap();
        assert!(change(&file, [("a", json!(1))].into_iter()).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{oops");
    }

    #[test]
    fn what_is_missing_or_silly_takes_its_default() {
        let s = Settings::read(&Map::new());
        assert_eq!((s.redact, s.effort.as_str(), s.model.as_str()), (true, "low", ORCHESTRATOR));
        assert_eq!(s.isolation, Isolation::default());
        for (kept, is) in [("net", Isolation::Net), ("off", Isolation::Off), ("silly", Isolation::default())] {
            assert_eq!(Settings::read(json!({"isolation": kept}).as_object().unwrap()).isolation, is);
        }
        let new = json!({"model": "opus", "agent": null, "redact": false, "effort": "silly"});
        let s = Settings::read(new.as_object().unwrap());
        assert_eq!((s.model.as_str(), s.agent.clone(), s.redact, s.effort.as_str()), ("opus", None, false, "low"));
    }
}
