//! Notes with a `---` header.
use std::collections::BTreeMap;

pub type Meta = BTreeMap<String, String>;

/// The header (keys in lowercase, values without quotes) and the body; `None` without a header.
pub fn read(text: &str) -> Option<(Meta, &str)> {
    let rest = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n"))?;
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            return Some((fields(&rest[..at]), &rest[at + line.len()..]));
        }
        at += line.len();
    }
    None
}

fn fields(header: &str) -> Meta {
    header
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            let key = key.trim();
            let named = !key.is_empty() && key.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-');
            named.then(|| (key.to_lowercase(), unquote(value.trim()).to_string()))
        })
        .collect()
}

fn unquote(v: &str) -> &str {
    let v = v.strip_prefix(['"', '\'']).unwrap_or(v);
    v.strip_suffix(['"', '\'']).unwrap_or(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_body() {
        let (meta, body) = read("---\nName: \"A b\"\r\nurl: http://x\n- no\n---\nbody\n---\n").unwrap();
        assert_eq!(meta["name"], "A b");
        assert_eq!(meta["url"], "http://x");
        assert_eq!(meta.len(), 2);
        assert_eq!(body, "body\n---\n");
        assert!(read("no header").is_none());
        assert!(read("---\nname: x\n").is_none());
    }
}
