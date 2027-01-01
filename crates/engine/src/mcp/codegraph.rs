//! What the code of the project imports and calls, and what a change reaches. It only reads. `CTUI_PROJECT_DIR` is its folder.
use super::{required, text};
use anyhow::{Context, anyhow, bail};
use phx_base::{env, paths};
use phx_codegraph as graph;
use phx_domain::session::Input;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const TOOLS: [&str; 5] =
    ["codegraph_impact", "codegraph_file", "codegraph_find", "codegraph_path", "codegraph_cycles"];

pub fn tools() -> Value {
    let string = |description: &str| json!({"type": "string", "description": description});
    let file = || string("path from the folder of the project, or the end of it");
    json!([
        {
            "name": TOOLS[0],
            "description": "What may be affected when a TypeScript, JavaScript, Python, Rust or Go file of this project changes: who needs it, directly and through others, the tests among them, and which functions call what it has, each with file and line. With `symbol`, only who takes that name, and its callers, direct and through others. Calls through a value (x.name()) are not seen. Use it before changing what others use.",
            "inputSchema": {"type": "object", "required": ["file"], "properties": {"file": file(), "symbol": string("a name of that file; a method as Type.method")}},
        },
        {
            "name": TOOLS[1],
            "description": "One file without reading it: its symbols with their lines, what it imports and calls, and who imports and calls it.",
            "inputSchema": {"type": "object", "required": ["file"], "properties": {"file": file()}},
        },
        {
            "name": TOOLS[2],
            "description": "Where functions, methods, components, classes, types and files whose name has this text are.",
            "inputSchema": {"type": "object", "required": ["name"], "properties": {"name": string("the name, or a part of it")}},
        },
        {
            "name": TOOLS[3],
            "description": "How one file comes to depend on another: the shortest chain of imports, or of names used from another file.",
            "inputSchema": {"type": "object", "required": ["from", "to"], "properties": {"from": file(), "to": file()}},
        },
        {
            "name": TOOLS[4],
            "description": "The circular imports of the project in TypeScript, JavaScript and Python (in Rust and Go they do no harm), and whether each is there at run time or only in the types.",
            "inputSchema": {"type": "object", "properties": {}},
        },
    ])
}

pub async fn call(tool: &str, args: &Input) -> anyhow::Result<String> {
    let cwd = env::var("CTUI_PROJECT_DIR").map(PathBuf::from).or_else(|| std::env::current_dir().ok());
    call_in(&cwd.context("the project's folder is gone")?, &paths::cache(), tool, args).await
}

async fn call_in(cwd: &Path, cache: &Path, tool: &str, args: &Input) -> anyhow::Result<String> {
    if !TOOLS.contains(&tool) {
        bail!("unknown tool: {tool}");
    }
    // Every time, so that it answers about the code as it is now: only what changed is read.
    let index = graph::index_in(cwd, cache).await.map_err(|e| anyhow!(e))?;
    let answer = match tool {
        "codegraph_impact" => {
            graph::impact(&index, required(args, "file")?, Some(text(args, "symbol")).filter(|s| !s.is_empty()))
        }
        "codegraph_file" => graph::file(&index, required(args, "file")?),
        "codegraph_find" => Ok(graph::find(&index, required(args, "name")?)),
        "codegraph_path" => graph::path(&index, required(args, "from")?, required(args, "to")?),
        _ => Ok(graph::cycles(&index)),
    };
    Ok(answer.map_err(|e| anyhow!(e))?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn answers_about_the_code_as_it_is_now() {
        let (dir, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write("a.ts", "export const a = 1;");
        write("b.ts", "import { a } from './a';");
        let call = async |tool: &str, args: Value| {
            call_in(dir.path(), cache.path(), tool, args.as_object().unwrap())
                .await
                .unwrap_or_else(|e| format!("error: {e}"))
        };
        assert!(call("codegraph_impact", json!({"file": "a.ts"})).await.contains(r#""direct_dependents":["b.ts:1"]"#));
        write("c.ts", "import './b';");
        assert!(call("codegraph_impact", json!({"file": "a.ts"})).await.contains("c.ts:1 via b.ts"));
        write("pay.go", "package shop\nfunc Pay() {}\n");
        write("cart.go", "package shop\nfunc Total() { Pay() }\n");
        let pay = call("codegraph_impact", json!({"file": "pay.go", "symbol": "Pay"})).await;
        assert!(pay.contains(r#""callers":["cart.go:2 Total"]"#), "{pay}");
        assert!(call("codegraph_file", json!({"file": "cart.go"})).await.contains("2: Total -> pay.go Pay"));
        assert_eq!(call("codegraph_impact", json!({})).await, "error: file is required");
        assert!(call("codegraph_file", json!({"file": "z.ts"})).await.starts_with("error: z.ts is not in the graph"));
        assert_eq!(call("nope", json!({})).await, "error: unknown tool: nope");
    }
}
