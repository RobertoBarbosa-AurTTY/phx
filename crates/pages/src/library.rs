//! The user's books, indexed by the Knowledge Engine (Python, optional). phx only reads its index.
use phx_base::{env, paths};
use serde_json::{Value, json};
use std::path::PathBuf;

pub const PROMPT: &str = "Library: the user's own technical books are indexed (mcp__library__library_search, library_read, library_books).
Consult them only when the user asks for it (the books, the library, a book or a page), or when the step of a study
plan you are teaching lists pages to read. Never search them on your own for a code or design problem.
When you do use them, cite each passage as library:<slug>#p<page>, exactly as the search returns it:
phx turns it into a link that opens the page in its reader. Do not cite pages you did not get from the tools.
The library tools are deferred: load them with ToolSearch (select:mcp__library__library_search,mcp__library__library_read,mcp__library__library_books) before the first use.";

fn python() -> PathBuf {
    paths::data().join("knowledge-venv/bin/python")
}

pub fn index() -> PathBuf {
    env::var("PHX_KNOWLEDGE_INDEX").map_or_else(|| paths::cache().join("knowledge"), PathBuf::from).join("index.sqlite")
}

/// Its MCP server, when the engine is installed and has books.
pub fn mcp_server() -> Option<Value> {
    (python().exists() && index().exists())
        .then(|| json!({"command": python(), "args": ["-m", "phx_knowledge.server"]}))
}
