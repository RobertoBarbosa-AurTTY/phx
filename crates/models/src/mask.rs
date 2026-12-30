//! What the helpers apply to everything they send out: the mask of the chat and a few rules more, which there would get in
//! the way (a chat needs its paths and addresses to work).
use phx_domain::redact::redact;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

static RULES: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        (r"\b[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\b", "‹IP›"),
        (
            r#"(?i)\b(\w*(?:password|passwd|secret|senha|token|api_?key)\w*\s*[:=]\s*)["']?[^\s"',;‹]{3,}["']?"#,
            "${1}‹SECRET›",
        ),
        (
            r"\b(?:[0-9]{3}\.?[0-9]{3}\.?[0-9]{3}-?[0-9]{2}|[0-9]{2}\.?[0-9]{3}\.?[0-9]{3}/?[0-9]{4}-?[0-9]{2})\b",
            "‹DOC›",
        ),
        (r"\b[0-9]{44}\b", "‹NFE_KEY›"),
        (r"(/home/|/mnt/c/Users/)[^/\s]+", "${1}‹USER›"),
    ]
    .map(|(pattern, to)| (Regex::new(pattern).expect("a constant pattern"), to))
    .into()
});

/// `project`: the folder whose `.env` values are masked too.
pub fn mask(text: &str, project: &Path) -> String {
    let masked = redact(text, project, false).text;
    RULES.iter().fold(masked, |text, (re, to)| re.replace_all(&text, *to).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_than_the_chat() {
        let out = mask("/home/ana/x 8.8.8.8 ORACLE_PASSWORD_X=abc123 11111111111 a@b.com", Path::new("/nonexistent"));
        assert_eq!(out, "/home/‹USER›/x ‹IP› ORACLE_PASSWORD_X=‹SECRET› ‹DOC› ‹EMAIL›");
    }
}
