//! A code editor: inside a bubble of the chat, or in a box for a `.md` file.
use crate::editor::Editor;
use crate::icons::I;
use crate::text::highlight::highlight;
use crate::text::{Row, Seg, fit, graphemes, ink, paint, row, sanitize, seg, spread, width};
use crate::theme::Theme;

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub editor: Editor,
    pub lang: String,
    pub label: String,
    pub original: String,
}

/// What the editor in the chat changes.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// What the model asks to do; saving allows it.
    Permission { tool: String },
    /// An edit that already ran.
    Applied { tool: String },
    /// Block `n` of code of an answer.
    Block { id: String, n: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CodeEdit {
    pub target: Target,
    pub code: Code,
}

impl CodeEdit {
    pub fn save_label(&self) -> &'static str {
        match self.target {
            Target::Permission { .. } => "save and allow",
            Target::Applied { .. } => "save to file",
            Target::Block { .. } => "save",
        }
    }
}

pub fn lang_of(path: &str) -> String {
    match path.rsplit_once('.').map(|(_, ext)| ext).filter(|e| !e.contains('/')) {
        Some("tsx" | "mts" | "cts") => "ts".into(),
        ext => ext.unwrap_or_default().into(),
    }
}

impl Code {
    pub fn new(text: impl Into<String>, lang: impl Into<String>, label: impl Into<String>) -> Self {
        let text = text.into();
        Self { editor: Editor::at_start(text.clone()), lang: lang.into(), label: label.into(), original: text }
    }

    pub fn changed(&self) -> bool {
        self.editor.value != self.original
    }

    /// Enter keeps the indentation of the line.
    pub fn new_line(&mut self) {
        let e = &mut self.editor;
        let line = &e.before()[e.line_start()..];
        let indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        e.insert(&format!("\n{indent}"));
    }

    /// Takes up to two spaces from the start of the line.
    pub fn dedent(&mut self) {
        let e = &mut self.editor;
        let start = e.line_start();
        let n = e.value[start..].chars().take(2).take_while(|c| *c == ' ').count();
        e.value.replace_range(start..start + n, "");
        e.cursor = e.cursor.saturating_sub(n).max(start);
    }

    /// The cursor where it was clicked, in columns as drawn (a tab is drawn as two).
    pub fn click(&mut self, line: usize, column: usize) {
        let text = self.editor.value.split('\n').nth(line).unwrap_or_default();
        let mut byte = 0;
        for g in graphemes(text) {
            if width(&sanitize(&text[..byte + g.len()])) > column {
                break;
            }
            byte += g.len();
        }
        self.editor.place(line, byte);
    }

    /// A header, one row for each line and a footer. The text carries `ce:pos:<line>:<column>`.
    pub fn rows(&self, cols: usize, t: &Theme, save: &str) -> Vec<Row> {
        let cursor_line = self.editor.line();
        let cursor_col = width(&sanitize(&self.editor.before()[self.editor.line_start()..]));
        let count = self.editor.value.split('\n').count();
        let digits = count.to_string().len().max(3);
        let room = cols.saturating_sub(digits + 4).max(8);
        // The cursor never leaves the box.
        let scroll = (cursor_col + 4).saturating_sub(room);

        let mut head =
            vec![ink(format!(" {} ", I.edit), t.yellow).bold(), ink(format!("editing {}", self.label), t.white)];
        if self.changed() {
            head.push(ink("  ● modified", t.yellow));
        }
        let buttons = vec![
            ink(format!(" {} {save} ", I.save), t.bg)
                .bg(if self.changed() { t.green } else { t.dim })
                .bold()
                .action("ce:save"),
            seg("  "),
            ink("esc cancel ", t.dim).action("ce:cancel"),
        ];
        let mut rows = vec![row(paint(spread(head, buttons, cols, None), Some(t.tool_bg))).bg(t.tool_bg)];
        for (i, raw) in self.editor.value.split('\n').enumerate() {
            let active = i == cursor_line;
            let bg = if active { t.selected } else { t.code_bg };
            let at = |col: usize| format!("ce:pos:{i}:{col}");
            let mark = if active { "▎" } else { " " };
            let number = ink(format!("{:>digits$} {mark} ", i + 1), if active { t.accent } else { t.dim });
            let mut segs = vec![number.action(at(scroll))];
            let mut col = 0;
            for s in highlight(&sanitize(raw), &self.lang, t) {
                let mut piece = s.with("");
                for g in graphemes(&s.text) {
                    let here = col;
                    col += width(g);
                    if here < scroll || col > scroll + room {
                        continue;
                    }
                    if active && here == cursor_col {
                        segs.extend((!piece.text.is_empty()).then(|| std::mem::replace(&mut piece, s.with(""))));
                        segs.push(s.with(g).fg(t.bg).bg(t.accent).action(at(here)));
                        continue;
                    }
                    if piece.text.is_empty() {
                        piece.action = Some(at(here).into());
                    }
                    piece.text.push_str(g);
                }
                segs.extend((!piece.text.is_empty()).then_some(piece));
            }
            if active && cursor_col >= col {
                segs.push(seg(" ").bg(t.accent).action(at(col)));
            }
            let segs: Vec<Seg> = paint(fit(segs, cols, bg), Some(bg));
            rows.push(row(segs).bg(bg).action(format!("ce:eol:{i}")));
        }
        let foot = " ⏎ new line · tab indents · click places the cursor · ctrl+s saves";
        rows.push(row(fit(vec![ink(foot, t.dim).italic().bg(t.code_bg)], cols, t.code_bg)).bg(t.code_bg));
        rows
    }

    /// With the lines scrolled to show the cursor, in `height` rows.
    pub fn window(&self, cols: usize, height: usize, t: &Theme) -> Vec<Row> {
        let mut rows = self.rows(cols, t, "save");
        let room = height.saturating_sub(2).max(1);
        let lines = rows.len() - 2;
        let top = self.editor.line().saturating_sub(room / 2).min(lines.saturating_sub(room));
        rows.drain(1 + (top + room).min(lines)..=lines);
        rows.drain(1..1 + top);
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{plain, width_of};
    use crate::theme::THEMES;

    #[test]
    fn draws_the_cursor_and_places_it_by_click() {
        let t = &THEMES[0];
        let mut c = Code::new("fn a() {\n\tdois\n}", "rs", "a.rs");
        c.click(1, 4);
        assert_eq!(c.editor.after(), "is\n}");
        let rows = c.rows(60, t, "save");
        assert!(rows.iter().all(|r| width_of(&r.segs) == 60), "{:?}", plain(&rows));
        let lit: Vec<&str> =
            rows.iter().flat_map(|r| &r.segs).filter(|s| s.bg == Some(t.accent)).map(|s| s.text.as_str()).collect();
        assert_eq!(lit, ["i"]);
        c.click(2, 99);
        assert_eq!(c.editor.cursor, c.editor.value.len());
    }

    #[test]
    fn keeps_the_indentation() {
        let mut c = Code::new("  a", "", "");
        c.editor.end();
        c.new_line();
        assert_eq!(c.editor.value, "  a\n  ");
        c.dedent();
        assert_eq!((c.editor.value.as_str(), c.changed()), ("  a\n", true));
    }

    #[test]
    fn a_long_line_and_a_long_file_follow_the_cursor() {
        let text = (0..50).map(|i| format!("line {i} {}", "x".repeat(80))).collect::<Vec<_>>().join("\n");
        let mut c = Code::new(text, "", "");
        c.editor.place(40, usize::MAX);
        let rows = c.window(40, 12, &THEMES[0]);
        assert_eq!(rows.len(), 12);
        assert!(plain(&rows).iter().any(|r| r.trim_start().starts_with("41 ▎")));
        assert!(rows.iter().any(|r| r.segs.iter().any(|s| s.bg == Some(THEMES[0].accent))));
    }
}
