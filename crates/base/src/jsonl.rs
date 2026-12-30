//! Files with one JSON per line: only ever appended to, so a crash loses at most the last line.
use serde::{Serialize, de::DeserializeOwned};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// Every line that can be read; none when there is no file.
pub fn read<T: DeserializeOwned>(file: &Path) -> Vec<T> {
    let bytes = std::fs::read(file).unwrap_or_default();
    bytes.split(|b| *b == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).collect()
}

pub fn append(file: &Path, row: &impl Serialize) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut line = serde_json::to_vec(row)?;
    line.push(b'\n');
    // One write: two processes appending at once never mix their lines.
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    options.mode(0o600);
    options.open(file)?.write_all(&line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_a_half_written_line() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x/rows.jsonl");
        append(&file, &1).unwrap();
        append(&file, &2).unwrap();
        std::fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(b"{\"a").unwrap();
        assert_eq!(read::<i32>(&file), [1, 2]);
        assert!(read::<i32>(&dir.path().join("none")).is_empty());
    }
}
