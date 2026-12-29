//! Secrets typed with `/secret`: they live here, in memory, and go only into the environment of the processes phx starts.
use std::collections::BTreeMap;
use std::sync::{LazyLock, RwLock};

static SECRETS: LazyLock<RwLock<BTreeMap<String, String>>> = LazyLock::new(Default::default);

pub fn set_secret(name: &str, value: &str) {
    if let Ok(mut all) = SECRETS.write() {
        all.insert(name.into(), value.into());
    }
}

/// (name, value) of each one.
pub fn secrets() -> Vec<(String, String)> {
    SECRETS.read().map(|all| all.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
}

/// The variable when it is set and not empty.
pub fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}
