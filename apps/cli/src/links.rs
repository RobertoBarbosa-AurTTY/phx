//! Places in the code (`src/a.rs:42`) and pages of books (`library:ddia#p42`), clickable.
use crate::text::Seg;
use phx_engine::refs;
use phx_pages::library;
use ratatui::style::Color;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

pub struct Links<'a> {
    pub cwd: &'a Path,
    /// The books there are, by slug.
    pub books: &'a [library::Book],
    pub color: Color,
}

impl Links<'_> {
    pub fn mark(&self, segs: Vec<Seg>) -> Vec<Seg> {
        segs.into_iter().flat_map(|s| if s.action.is_some() { vec![s] } else { self.split(s) }).collect()
    }

    fn split(&self, s: Seg) -> Vec<Seg> {
        static PAGE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"library:([\w.-]+)#p(\d+)").expect("a constant pattern"));
        let mut found: Vec<(usize, usize, String)> = vec![];
        if s.text.contains(':') {
            let code = refs::find(&s.text, self.cwd).into_iter();
            found.extend(code.map(|r| (r.start, r.end, format!("src:{}:{}", r.line, r.path.display()))));
            let pages = PAGE.captures_iter(&s.text).filter(|m| self.books.iter().any(|b| b.slug == m[1]));
            found.extend(
                pages.filter_map(|m| m.get(0).map(|all| (all.start(), all.end(), format!("book:{}:{}", &m[2], &m[1])))),
            );
            found.sort_by_key(|f| f.0);
        }
        let (mut out, mut last) = (vec![], 0);
        for (start, end, action) in found {
            if start < last {
                continue;
            }
            if start > last {
                out.push(s.with(&s.text[last..start]));
            }
            out.push(s.with(&s.text[start..end]).fg(self.color).underline().action(action));
            last = end;
        }
        if last < s.text.len() || out.is_empty() {
            out.push(s.with(&s.text[last..]));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::seg;

    #[test]
    fn only_what_exists_is_a_link() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), "").unwrap();
        let links = Links { cwd: dir.path(), books: &[], color: Color::Blue };
        let segs = links.mark(vec![seg("see a.rs:3 and b.rs:4, library:gone#p2")]);
        assert_eq!(
            segs.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
            ["see ", "a.rs:3", " and b.rs:4, library:gone#p2"]
        );
        assert_eq!(segs[1].action.as_deref(), Some(format!("src:3:{}/a.rs", dir.path().display()).as_str()));
    }
}
