//! The blocks of code in the Markdown of an answer: finding one by its number, and changing it.

/// ```` ```lang ````: the mark that closes it, and the language.
pub fn fence(line: &str) -> Option<(&'static str, &str)> {
    let line = line.trim_start();
    let mark = ["```", "~~~"].into_iter().find(|m| line.starts_with(m))?;
    let lang = line[3..].trim_start();
    let end = lang.find(|c: char| !(c.is_alphanumeric() || "_+-".contains(c))).unwrap_or(lang.len());
    Some((mark, &lang[..end]))
}

/// Drawn as a chart instead of as code, so it is not counted among the blocks.
pub fn is_widget(lang: &str) -> bool {
    matches!(lang.to_lowercase().as_str(), "chart" | "bar" | "bars" | "progress")
}

/// The blocks of code of a text: language, and the lines from and to (without the marks).
fn code_blocks(lines: &[&str]) -> Vec<(String, usize, usize)> {
    let (mut found, mut i) = (vec![], 0);
    while i < lines.len() {
        if let Some((mark, lang)) = fence(lines[i]) {
            let end = (i + 1..lines.len()).find(|j| lines[*j].trim_start().starts_with(mark)).unwrap_or(lines.len());
            if !is_widget(lang) {
                found.push((lang.to_lowercase(), i + 1, end));
            }
            i = end;
        }
        i += 1;
    }
    found
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub lang: String,
    pub text: String,
}

/// Block `n` of code.
pub fn code_at(source: &str, n: usize) -> Option<Code> {
    let lines: Vec<&str> = source.split('\n').collect();
    let (lang, from, to) = code_blocks(&lines).into_iter().nth(n)?;
    Some(Code { lang, text: lines[from..to].join("\n") })
}

/// The same text with block `n` changed.
pub fn replace_code(source: &str, n: usize, code: &str) -> Option<String> {
    let lines: Vec<&str> = source.split('\n').collect();
    let (_, from, to) = code_blocks(&lines).into_iter().nth(n)?;
    Some([&lines[..from], &[code], &lines[to..]].concat().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_of_code_is_found_and_changed_by_its_number() {
        let text = "```chart\na: 1\n```\n```js\none\n```\ntext\n~~~\ntwo\n~~~";
        assert_eq!(code_at(text, 0), Some(Code { lang: "js".into(), text: "one".into() }));
        assert_eq!(replace_code(text, 1, "2\n3").unwrap(), text.replace("two", "2\n3"));
        assert_eq!(code_at(text, 2), None);
    }
}
