//! What the pages beside the chat show: the books, the maps of what is remembered, the architecture of a project, the voice.
//!
//! Errors come as the sentence the page shows; what is behind them goes to the log.
pub mod architecture;
pub mod archive;
pub mod books;
pub mod context_map;
pub mod graph;
pub mod icons;
pub mod knowledge_map;
pub mod library;
pub mod memory_map;
pub mod python;
pub mod setup;
pub mod voice;

/// What went wrong, as the user reads it.
pub type Problem = String;

/// The sentence for the user, with the cause in the log.
pub(crate) fn because<E: std::fmt::Display>(text: &str) -> impl FnOnce(E) -> Problem {
    move |cause| {
        eprintln!("phx: {text} {cause}");
        text.to_string()
    }
}
