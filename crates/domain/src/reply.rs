//! Replying to one message of the thread. The chat shows a quote; the model receives a short anchor before the question,
//! so that it is about that message and not about what was said last. The conversation itself stays in the session.
use crate::state::{Block, Quote};
use regex::Regex;
use std::sync::LazyLock;

/// One plain line that tells a message from the others.
pub fn excerpt_of(text: &str) -> String {
    const MAX: usize = 200;
    static MARKUP: LazyLock<[(Regex, &str); 4]> = LazyLock::new(|| {
        [
            (r"```[^\n]*\n?|```", " "),
            (r"!\[[^\]]*\]\([^)]*\)", " [image] "),
            (r"\[([^\]]*)\]\([^)]*\)", "$1"),
            (r"[#*_`~>]", ""),
        ]
        .map(|(p, to)| (Regex::new(p).expect("a constant pattern"), to))
    });
    let plain = MARKUP.iter().fold(text.to_string(), |t, (re, to)| re.replace_all(&t, *to).into_owned());
    one_line(&plain, MAX)
}

/// Spaces and line breaks become one space, and what passes `max` characters becomes "…".
pub(crate) fn one_line(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let cut: String = line.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

/// `None` when there is nothing to point at.
pub fn quote_of(block: &Block) -> Option<Quote> {
    let (author, mut excerpt) = match block {
        Block::User(b) => ("you", excerpt_of(&b.text)),
        Block::Text(b) => (b.agent.map_or("claude", |a| a.name()), excerpt_of(&b.text)),
        _ => return None,
    };
    if excerpt.is_empty() && matches!(block, Block::User(b) if !b.images.is_empty()) {
        excerpt = "[image]".into();
    }
    (!excerpt.is_empty()).then(|| Quote { block_id: block.id().into(), author: author.into(), excerpt })
}

const BEFORE: &str = "[The question below is about this specific message from the history (by ";
const AFTER: &str = "), not about the later messages:]";

/// What the model receives: the anchor, then the user's words unchanged.
pub fn with_reply(text: &str, reply: Option<&Quote>) -> String {
    match reply {
        None => text.into(),
        Some(q) => format!("{BEFORE}{}{AFTER}\n> {}\n\n{text}", q.author, one_line(&q.excerpt, usize::MAX)),
    }
}

/// Splits a stored message back into the question and its quote.
pub fn peel_reply(text: &str) -> (&str, Option<Quote>) {
    let peeled = || {
        let (author, rest) = text.strip_prefix(BEFORE)?.split_once(AFTER)?;
        let (excerpt, question) = rest.strip_prefix("\n> ")?.split_once("\n\n")?;
        let whole = !author.contains([')', '\n']) && !excerpt.contains('\n');
        whole.then(|| (question, Quote { block_id: String::new(), author: author.into(), excerpt: excerpt.into() }))
    };
    peeled().map_or((text, None), |(question, quote)| (question, Some(quote)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{TextBlock, Tone};

    #[test]
    fn a_reply_round_trips() {
        let quote = Quote { block_id: String::new(), author: "claude".into(), excerpt: "the cache stays".into() };
        let sent = with_reply("does this apply?\n\nreally?", Some(&quote));
        assert!(sent.starts_with("[The question below is about this specific message from the history (by claude)"));
        assert!(sent.contains("\n> the cache stays\n"));
        assert_eq!(peel_reply(&sent), ("does this apply?\n\nreally?", Some(quote)));
        assert_eq!(peel_reply("just a question"), ("just a question", None));
        assert_eq!(with_reply("just a question", None), "just a question");
    }

    #[test]
    fn markdown_collapses_into_one_short_line() {
        let text = "### title\n\nsee `cache` and\n```ts\nconst x = 1\n```\n> [a](b) ![c](d)";
        assert_eq!(excerpt_of(text), "title see cache and const x = 1 a [image]");
        assert_eq!(excerpt_of(&"é".repeat(300)).chars().count(), 200);
    }

    #[test]
    fn only_messages_are_quoted() {
        let block =
            Block::Text(TextBlock { id: "a4".into(), text: "message four".into(), at: None, agent: None, model: None });
        assert_eq!(
            quote_of(&block),
            Some(Quote { block_id: "a4".into(), author: "claude".into(), excerpt: "message four".into() })
        );
        let mut tab = crate::tab::tests::tab();
        tab.notice("x", Tone::Info);
        assert_eq!(quote_of(&tab.blocks[0]), None);
    }
}
