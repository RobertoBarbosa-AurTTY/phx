//! A text with a cursor. The cursor is a position in bytes, always between two letters.
use crate::text::graphemes;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Editor {
    pub value: String,
    pub cursor: usize,
}

/// The `@word` or `/word` being typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: char,
    pub query: String,
    pub start: usize,
}

impl Editor {
    /// With the cursor at the end.
    pub fn at_end(value: impl Into<String>) -> Self {
        let value = value.into();
        Self { cursor: value.len(), value }
    }

    /// With the cursor at the start.
    pub fn at_start(value: impl Into<String>) -> Self {
        Self { value: value.into(), cursor: 0 }
    }

    pub fn before(&self) -> &str {
        &self.value[..self.cursor]
    }

    pub fn after(&self) -> &str {
        &self.value[self.cursor..]
    }

    pub fn insert(&mut self, text: &str) {
        self.value.insert_str(self.cursor, text);
        self.cursor += text.len();
    }

    pub fn left(&mut self) {
        let len = graphemes(self.before()).next_back().map_or(0, str::len);
        self.cursor -= len;
    }

    pub fn right(&mut self) {
        let len = graphemes(self.after()).next().map_or(0, str::len);
        self.cursor += len;
    }

    /// Takes out what is between `from` and the cursor.
    fn cut_back(&mut self, from: usize) {
        self.value.replace_range(from..self.cursor, "");
        self.cursor = from;
    }

    pub fn backspace(&mut self) {
        let end = self.cursor;
        self.left();
        self.value.replace_range(self.cursor..end, "");
    }

    pub fn delete(&mut self) {
        let len = graphemes(self.after()).next().map_or(0, str::len);
        self.value.replace_range(self.cursor..self.cursor + len, "");
    }

    pub fn line_start(&self) -> usize {
        self.before().rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self) -> usize {
        self.after().find('\n').map_or(self.value.len(), |i| self.cursor + i)
    }

    pub fn home(&mut self) {
        self.cursor = self.line_start();
    }

    pub fn end(&mut self) {
        self.cursor = self.line_end();
    }

    pub fn delete_word(&mut self) {
        let kept = self.before().trim_end();
        let from =
            kept.rfind(char::is_whitespace).map_or(0, |i| i + kept[i..].chars().next().map_or(0, char::len_utf8));
        self.cut_back(from);
    }

    pub fn delete_to_line_start(&mut self) {
        self.cut_back(self.line_start());
    }

    /// False when there is no line there.
    pub fn up(&mut self) -> bool {
        let start = self.line_start();
        if start == 0 {
            return false;
        }
        let column = self.before()[start..].chars().count();
        self.cursor = start - 1;
        self.home();
        self.go_to_column(column);
        true
    }

    pub fn down(&mut self) -> bool {
        let end = self.line_end();
        if end == self.value.len() {
            return false;
        }
        let column = self.before()[self.line_start()..].chars().count();
        self.cursor = end + 1;
        self.go_to_column(column);
        true
    }

    fn go_to_column(&mut self, column: usize) {
        let line = &self.value[self.cursor..self.line_end()];
        self.cursor += line.char_indices().nth(column).map_or(line.len(), |(i, _)| i);
    }

    /// The line of the cursor, from 0.
    pub fn line(&self) -> usize {
        self.before().matches('\n').count()
    }

    /// The cursor at a line and at a byte of it; `usize::MAX` is its end.
    pub fn place(&mut self, line: usize, byte: usize) {
        let start = self.value.match_indices('\n').map(|(i, _)| i + 1).take(line).last().unwrap_or(0);
        self.cursor = start;
        let mut at = start + byte.min(self.line_end() - start);
        while !self.value.is_char_boundary(at) {
            at -= 1;
        }
        self.cursor = at;
    }

    pub fn token(&self) -> Option<Token> {
        let before = self.before();
        let word =
            before.rfind(char::is_whitespace).map_or(0, |i| i + before[i..].chars().next().map_or(0, char::len_utf8));
        let kind = before[word..].chars().next()?;
        let fits = kind == '@' || (kind == '/' && word == 0);
        fits.then(|| Token { kind, query: before[word + 1..].into(), start: word })
    }

    /// Puts `text` in the place of the word that starts at `start`.
    pub fn replace_token(&mut self, start: usize, text: &str) {
        let rest = self.after().trim_start_matches(|c: char| !c.is_whitespace()).to_string();
        self.value = format!("{}{text}{rest}", &self.value[..start]);
        self.cursor = start + text.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_whole_letters() {
        let mut e = Editor::at_end("olá 👩‍💻");
        e.backspace();
        assert_eq!((e.value.as_str(), e.cursor), ("olá ", 5));
        e.left();
        e.backspace();
        e.insert("a");
        assert_eq!(e.value, "ola ");
        e.end();
        e.delete_word();
        assert_eq!(e.value, "");
    }

    #[test]
    fn moves_between_lines() {
        let mut e = Editor::at_end("ação longa\nb\nterceira");
        e.place(0, usize::MAX);
        assert!(e.down() && e.down() && !e.down());
        assert_eq!((e.line(), e.before()), (2, "ação longa\nb\nt"));
        assert!(e.up());
        e.delete_to_line_start();
        assert_eq!(e.value, "ação longa\n\nterceira");
        e.place(0, 2);
        assert_eq!(e.cursor, 1, "never inside a letter");
    }

    #[test]
    fn the_word_being_typed() {
        let mut e = Editor::at_end("veja @src/ma");
        assert_eq!(e.token(), Some(Token { kind: '@', query: "src/ma".into(), start: 5 }));
        e.replace_token(5, "@src/main.rs ");
        assert_eq!(e.value, "veja @src/main.rs ");
        assert_eq!(Editor::at_end("/mo").token().map(|t| t.query), Some("mo".into()));
        assert!(Editor::at_end("a /mo").token().is_none() && Editor::at_end("a@b").token().is_none());
    }
}
