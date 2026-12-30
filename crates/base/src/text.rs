//! Small operations on text that never cut a character in half.
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

static ESCAPES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[PX^_][^\x1b]*\x1b\\|\x1b.|[\x00-\x08\x0b-\x1f\x7f\u{80}-\u{9f}]")
        .expect("a constant pattern")
});

/// Without terminal escapes and control characters (tabs become spaces, line breaks stay).
pub fn sanitize(text: &str) -> String {
    ESCAPES.replace_all(text, "").replace('\t', "  ")
}

/// The first `max` characters.
pub fn head(text: &str, max: usize) -> &str {
    text.char_indices().nth(max).map_or(text, |(i, _)| &text[..i])
}

/// The last `max` characters.
pub fn tail(text: &str, max: usize) -> &str {
    if max == 0 {
        return "";
    }
    text.char_indices().rev().nth(max - 1).map_or(text, |(i, _)| &text[i..])
}

/// Without accents and capitals, to compare what people write.
pub fn fold(text: &str) -> String {
    text.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_on_characters() {
        assert_eq!((head("ação", 3), tail("ação", 2), tail("a", 5), tail("a", 0)), ("açã", "ão", "a", ""));
    }

    #[test]
    fn removes_what_a_terminal_would_obey() {
        assert_eq!(sanitize("\x1b[31mred\x1b[0m\x1b]0;title\x07 \u{9b}x\ta\n"), "red x  a\n");
    }
}
