//! The languages the graph reads, told by the name of the file.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    /// TypeScript and JavaScript.
    Script,
    Python,
    Rust,
    Go,
}

/// Made by programs or by others, even when they are in git.
const NOT_OURS: [&str; 8] =
    ["node_modules", ".git", "target", "vendor", ".venv", "venv", "__pycache__", "site-packages"];
/// Only for scripts: in Go and Rust these are good names for a package.
const BUILT: [&str; 5] = ["dist", "build", "coverage", ".next", "out"];

impl Lang {
    /// Of a file that people wrote.
    pub fn of(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let lang = match name.rsplit_once('.')?.1 {
            "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Self::Script,
            "py" => Self::Python,
            "rs" => Self::Rust,
            "go" => Self::Go,
            _ => return None,
        };
        let skip = |part: &str| match lang {
            // As it always was: a `vendor` with scripts is shown.
            Self::Script => ["node_modules", ".git", "target"].contains(&part) || BUILT.contains(&part),
            _ => NOT_OURS.contains(&part),
        };
        let made = lang == Self::Script && name.contains(".min.") || path.split('/').any(skip);
        (!made).then_some(lang)
    }

    /// The language whose package starts in the folder of this file.
    pub fn of_manifest(name: &str) -> Option<Self> {
        match name {
            "Cargo.toml" => Some(Self::Rust),
            "go.mod" => Some(Self::Go),
            "pyproject.toml" | "setup.py" | "setup.cfg" | "requirements.txt" => Some(Self::Python),
            "package.json" | "tsconfig.json" | "deno.json" => Some(Self::Script),
            _ => None,
        }
    }

    /// Whether the files run one after the other as they are imported, so that a circle of them can break the program.
    pub fn loads_in_order(self) -> bool {
        matches!(self, Self::Script | Self::Python)
    }

    pub fn is_test(self, path: &str) -> bool {
        let name = path.rsplit('/').next().unwrap_or(path);
        let inside = |folder: &str| path.split('/').rev().skip(1).any(|p| p == folder);
        match self {
            Self::Script => {
                name.contains(".test.") || name.contains(".spec.") || path.split('/').any(|p| p == "__tests__")
            }
            Self::Python => {
                name.starts_with("test_") || name.ends_with("_test.py") || name == "conftest.py" || inside("tests")
            }
            Self::Rust => name == "tests.rs" || inside("tests"),
            Self::Go => name.ends_with("_test.go"),
        }
    }
}
