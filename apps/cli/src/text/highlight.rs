//! Colours for code: one set of rules for every language. Good enough to read, not a parser.
use super::{Seg, ink};
use crate::theme::Theme;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static KEYWORDS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "abstract as async await break case catch class const continue declare default defer delete do else enum \
     export extends false finally fn for from func function go if impl implements import in instanceof interface \
     let loop match mod module mut namespace new nil None null of package private protected pub public readonly \
     return select self static struct super switch this throw true True False try type typeof undefined union \
     unsafe use var void where while with yield def elif except lambda pass raise not and or is then fi done esac \
     local echo int char float double long unsigned bool string number boolean any never unknown keyof satisfies"
        .split_whitespace()
        .collect()
});

static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?P<comment>//.*$|/\*.*?\*/|#.*$|--.*$)|(?P<string>"(?:[^"\\]|\\.)*"?|'(?:[^'\\]|\\.)*'?|`(?:[^`\\]|\\.)*`?)|(?P<number>\b\d[\d_.xXa-fA-F]*\b)|(?P<word>[A-Za-z_$][\w$]*)"#,
    )
    .expect("a constant pattern")
});

pub fn highlight(line: &str, lang: &str, t: &Theme) -> Vec<Seg> {
    let lang = lang.to_lowercase();
    let hash = matches!(
        lang.as_str(),
        "sh" | "bash"
            | "zsh"
            | "shell"
            | "py"
            | "python"
            | "rb"
            | "ruby"
            | "yaml"
            | "yml"
            | "toml"
            | "conf"
            | "make"
            | "makefile"
            | "dockerfile"
    );
    let dash = matches!(lang.as_str(), "sql" | "lua" | "haskell");
    let mut segs = vec![];
    let (mut printed, mut from) = (0, 0);
    while let Some(m) = TOKEN.captures_at(line, from) {
        let Some(whole) = m.get(0) else { break };
        let token = whole.as_str();
        if m.name("comment").is_some() && ((token.starts_with('#') && !hash) || (token.starts_with("--") && !dash)) {
            // Not a comment here: go on after the mark.
            from = whole.start() + 1;
            continue;
        }
        if whole.start() > printed {
            segs.push(ink(&line[printed..whole.start()], t.text));
        }
        let called = line[whole.end()..].trim_start().starts_with('(');
        segs.push(if m.name("comment").is_some() {
            ink(token, t.dim).italic()
        } else if m.name("string").is_some() {
            ink(token, t.green)
        } else if m.name("number").is_some() {
            ink(token, t.accent)
        } else if KEYWORDS.contains(token) {
            ink(token, t.purple)
        } else if called {
            ink(token, t.blue)
        } else if token.starts_with(|c: char| c.is_ascii_uppercase()) {
            ink(token, t.yellow)
        } else {
            ink(token, t.text)
        });
        (printed, from) = (whole.end(), whole.end());
    }
    if printed < line.len() {
        segs.push(ink(&line[printed..], t.text));
    }
    segs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::THEMES;

    #[test]
    fn colours_by_kind_and_loses_nothing() {
        let t = &THEMES[0];
        let of = |line: &str, lang: &str, word: &str| {
            let segs = highlight(line, lang, t);
            assert_eq!(segs.iter().map(|s| s.text.as_str()).collect::<String>(), line);
            segs.iter().find(|s| s.text == word).and_then(|s| s.fg)
        };
        assert_eq!(of("let x = call(1); // é", "rs", "// é"), Some(t.dim));
        assert_eq!(of("let x = call(1);", "rs", "call"), Some(t.blue));
        assert_eq!(of("#[test] fn a() {}", "rs", "fn"), Some(t.purple));
        assert_eq!(of("# note", "py", "# note"), Some(t.dim));
        assert_eq!(of("a -- \"b\"", "js", "\"b\""), Some(t.green));
    }
}
