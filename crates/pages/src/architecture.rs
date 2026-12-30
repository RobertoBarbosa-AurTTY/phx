//! The architecture the user drew for a project, kept in its `docs/`.
use std::path::Path;

pub const FILE: &str = "docs/architecture.generated.md";

/// What the model is told in a project that has one.
pub fn prompt(cwd: &Path) -> Option<String> {
    cwd.join(FILE).exists().then(|| {
        format!(
            "The user decided the architecture of this project in {FILE}. Read it before you plan, write or change code, and follow it. Ask the user about what it marks as \"to decide\" when your work depends on it, and before going against it. It is made from docs/architecture.json: to change the architecture, follow the user's request there, never in the generated file."
        )
    })
}
