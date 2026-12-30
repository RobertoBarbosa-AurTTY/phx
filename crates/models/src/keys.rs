//! API keys: from the environment or from a file only the user can read. They never go to the chat, the config or a log,
//! and not even to the programs that use them: the proxy puts them in the request.
use phx_base::{env, files, paths};
use std::io;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Deepseek,
    /// The free model's.
    Sandbase,
    /// A second one, which goes on when the first is spent.
    SandbaseB,
}

impl Key {
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Deepseek => ("DEEPSEEK_API_KEY", "deepseek.key"),
            Self::Sandbase => ("SANDBASE_API_KEY", "sandbase.key"),
            Self::SandbaseB => ("SANDBASE_API_KEY_B", "sandbase-b.key"),
        }
    }

    pub fn file_name(self) -> &'static str {
        self.names().1
    }

    pub fn file(self) -> PathBuf {
        paths::config().join(self.file_name())
    }

    pub fn read(self) -> Option<String> {
        let saved = || std::fs::read_to_string(self.file()).ok();
        env::var(self.names().0).or_else(saved).map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
    }

    pub fn save(self, key: &str) -> io::Result<()> {
        files::write_private(&self.file(), format!("{}\n", key.trim()))
    }

    /// Why this key is no good; `None` when it is, or when nobody can tell now. With a wrong one Claude Code would retry
    /// the refusal while the chat only shows "thinking".
    pub async fn problem(self, key: &str) -> Option<&'static str> {
        let key = key.trim();
        if key.is_empty() || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Some("that is not an API key");
        }
        let (url, refused) = match self {
            Self::Deepseek if !key.starts_with("sk-") => {
                return Some("that is not an API key: it starts with sk- (platform.deepseek.com/api_keys)");
            }
            Self::Deepseek => (
                "https://api.deepseek.com/user/balance",
                "DeepSeek refused that key: check it or create another at platform.deepseek.com/api_keys",
            ),
            _ => ("https://api.sandbase.ai/v1/models", "SandBase refused that key: check it in the SandBase dashboard"),
        };
        let asked = reqwest::Client::new().get(url).bearer_auth(key).timeout(Duration::from_secs(10)).send().await;
        asked.is_ok_and(|r| matches!(r.status().as_u16(), 401 | 403)).then_some(refused)
    }
}

/// The free keys, the one to use first. They are one pool: A until its day is spent, then B.
pub fn free_keys(used_today: u32) -> Vec<String> {
    let (a, b) = (Key::Sandbase.read(), Key::SandbaseB.read());
    order(a, b, used_today)
}

fn order(a: Option<String>, b: Option<String>, used_today: u32) -> Vec<String> {
    let b_first = used_today >= crate::free::KEY_LIMIT;
    let (first, second) = if b_first { (b, a) } else { (a, b) };
    first.into_iter().chain(second).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_key_serves_until_its_day_is_spent() {
        let keys = |used| order(Some("a".into()), Some("b".into()), used);
        assert_eq!(
            (keys(0), keys(199), keys(200)),
            (vec!["a".into(), "b".into()], vec!["a".into(), "b".into()], vec!["b".into(), "a".into()])
        );
        assert_eq!(order(Some("a".into()), None, 300), ["a"]);
    }

    #[tokio::test]
    async fn what_is_not_a_key_is_refused_without_asking_anyone() {
        for bad in ["", "hello", "sk-a b"] {
            assert!(Key::Deepseek.problem(bad).await.is_some(), "{bad}");
        }
    }
}
