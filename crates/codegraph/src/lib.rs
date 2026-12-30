//! The graph of a project of TypeScript or JavaScript: its files, what they declare and what they import.
//!
//! It reads the code and never runs it. What it says comes from imports that are written there; which function calls which
//! would need the types, and is not claimed.
mod alias;
mod answers;
mod graph;
mod index;
mod parse;

pub use answers::{cycles, file, find, impact, path};
pub use graph::{Index, Reached};
pub use index::{applies, index, index_in, source};
