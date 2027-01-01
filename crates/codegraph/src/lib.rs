//! The graph of a project of TypeScript, JavaScript, Python, Rust or Go: its files, what they declare, what they import and
//! which function calls which.
//!
//! It reads the code and never runs it. What it says comes from names that are written there; a call through a value would
//! need the types, and is not claimed.
mod alias;
mod answers;
mod go;
mod graph;
mod index;
mod lang;
mod links;
mod parse;
mod python;
mod rust;
mod sitter;

pub use answers::{cycles, file, find, impact, path};
pub use graph::{Index, Reached};
pub use index::{applies, index, index_in, source};
