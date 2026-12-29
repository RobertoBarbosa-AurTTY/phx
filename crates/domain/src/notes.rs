//! Personal notes: one Markdown file each, newest first.
use phx_base::{env, files, paths};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub path: PathBuf,
    pub title: String,
    pub modified: SystemTime,
}

pub fn folder() -> PathBuf {
    env::var("PHX_NOTES_DIR").map_or_else(|| paths::data().join("notes"), |dir| paths::expand_home(&dir))
}

pub fn list(folder: &Path) -> Vec<Note> {
    let mut notes: Vec<Note> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
        .filter_map(|e| {
            let path = e.path();
            let title = path.file_stem()?.to_string_lossy().into_owned();
            Some(Note { modified: e.metadata().ok()?.modified().ok()?, title, path })
        })
        .collect();
    notes.sort_by_key(|n| std::cmp::Reverse(n.modified));
    notes
}

/// `<title>.md`, with " 2", " 3"… when it is taken.
pub fn create(folder: &Path, title: &str) -> io::Result<PathBuf> {
    let clean: String = title.chars().filter(|c| !"\\/:*?\"<>|".contains(*c) && !c.is_control()).collect();
    let name: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let name = name.trim();
    if name.is_empty() {
        return Err(io::Error::other("give the note a title"));
    }
    let numbered = (2..).map(|n| folder.join(format!("{name} {n}.md")));
    let path = std::iter::once(folder.join(format!("{name}.md"))).chain(numbered).find(|p| !p.exists());
    let path = path.unwrap_or_default();
    files::write(&path, format!("# {name}\n\n"))?;
    Ok(path)
}

/// For the pass that corrects a note.
pub const PROOFREADER: &str = "You are a proofreader. Work in the language the text is written in, and keep it in that language. \
Fix spelling, accents, agreement, punctuation and typos. \
Keep the author's voice, style, vocabulary and order of ideas: do not rewrite, summarize or add anything. \
Keep the existing Markdown formatting (including a `# ...` title on the first line) and separate paragraphs with a blank line. \
Reply ONLY with the corrected text, without comments or code fences.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_lists() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("sub/notes");
        assert!(list(&folder).is_empty());
        let make = |title: &str| paths::base_name(&create(&folder, title).unwrap());
        assert_eq!(make("  My/Text:  \"test\"  <ok>  "), "MyText test ok.md");
        assert_eq!([make("idea"), make("idea"), make("idea")], ["idea.md", "idea 2.md", "idea 3.md"]);
        assert_eq!(fs::read_to_string(folder.join("idea 2.md")).unwrap(), "# idea\n\n");
        assert_eq!(make(&"a".repeat(120)).len(), 83);
        assert!(create(&folder, " /// ").is_err());
        fs::write(folder.join("image.png"), "x").unwrap();
        let old = fs::File::options().append(true).open(folder.join("idea.md")).unwrap();
        old.set_modified(SystemTime::UNIX_EPOCH).unwrap();
        let notes = list(&folder);
        assert_eq!((notes.len(), notes[4].title.as_str()), (5, "idea"));
    }
}
