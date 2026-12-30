//! What the orchestrator hands to DeepSeek: text work for the free model, and code for the paid one, on a copy.
use super::required;
use anyhow::{Context, bail};
use phx_domain::session::Input;
use phx_models::{delegate, helper};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub fn tools() -> Value {
    let string = |description: &str| json!({"type": "string", "description": description});
    let free = json!({"type": "object", "required": ["task"], "properties": {
        "task": string("what to do with the text and the files, and the format of the answer"),
        "text": string("text to work on"),
        "files": {"type": "array", "items": {"type": "string"}, "description": "absolute paths of files to read"},
        "project": string("absolute path of the project: the values of its .env are masked too"),
        "max_tokens": {"type": "integer", "minimum": 100, "maximum": 8000, "description": "limit of the answer (default 3000)"},
    }});
    let id = json!({"type": "object", "required": ["id"], "properties": {"id": string("the patch id returned by delegate_code")}});
    json!([
        {
            "name": "summarize_document",
            "description": "Offloads text-only tasks to free DeepSeek (key A, 200/day): writing documentation, README, docstrings, summaries of code/logs/diffs and classifications. Use it instead of spending Claude on that; review the result before applying it. Pass files by path so the content does not go through Claude. Everything is masked (LGPD) before leaving the machine.",
            "inputSchema": free,
        },
        {
            "name": "extract",
            "description": "Offloads information extraction and helper tasks to free DeepSeek (key B, 200/day): listing fields, endpoints, tables, dependencies, building JSON/CSV from text or code, comparing lists. Pass files by path so the content does not go through Claude. Everything is masked (LGPD) before leaving the machine.",
            "inputSchema": free,
        },
        {
            "name": "delegate_code",
            "description": "Delegates well-scoped code work to DeepClaude (Claude Code running on DeepSeek, paid API, much cheaper than Claude): unit tests, simple debugging, fixing an isolated error, a small and well-specified feature. It edits a COPY of the repository (git worktree with the folder's current state); this MCP runs the `test` in the copy and returns the real exit code and the diff. The user's folder only changes with apply_delegation. Use it only after the user approved the change. Describe the task as for a junior dev: files, what to change and done criteria; always pass the test command. Do not use it for architecture or complex business rules.",
            "inputSchema": {"type": "object", "required": ["task", "directory", "context"], "properties": {
                "task": string("the complete, scoped request: files, change and done criteria"),
                "directory": string("absolute path of the repository (or of a folder inside it) where it works"),
                "test": string("command that proves the change (e.g. bun test src/x.test.ts); runs in the copy, from `directory`"),
                "context": string("context already gathered with `extract` (free): files and lines involved, signatures, call sites, conventions. Without it the executor pays to explore the repository; gather it first with extract."),
                "level": {"type": "string", "enum": ["flash", "pro"], "description": "flash (default, cheap) or pro; pro is only accepted after 2 flash failures in this project"},
            }},
        },
        {
            "name": "apply_delegation",
            "description": "Applies the patch of an already reviewed delegation to the user's folder (git apply). Use it only after reviewing the diff and seeing the proof pass.",
            "inputSchema": id,
        },
        {
            "name": "discard_delegation",
            "description": "Discards the patch of a delegation that is no good. The user's folder does not change.",
            "inputSchema": id,
        },
    ])
}

fn read<T: DeserializeOwned>(args: &Input) -> anyhow::Result<T> {
    T::deserialize(Value::Object(args.clone())).context("invalid arguments")
}

pub async fn call(tool: &str, args: &Input) -> anyhow::Result<String> {
    let free = "Do the task yourself or ask the user";
    match tool {
        "summarize_document" => helper::ask(helper::Kind::Summary, &read(args)?).await.context(free),
        "extract" => helper::ask(helper::Kind::Extract, &read(args)?).await.context(free),
        "delegate_code" => delegate::delegate(&read(args)?).await.context("nothing changed in the user's folder"),
        "apply_delegation" => delegate::apply(required(args, "id")?).await,
        "discard_delegation" => delegate::discard(required(args, "id")?),
        other => bail!("unknown tool: {other}"),
    }
}
