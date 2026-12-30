//! Every request carries the whole conversation, and most of it is what tools returned. After a few turns the model only
//! needs to know that they ran: for providers without a prompt cache, old results become one line.
use serde_json::{Value, json};
use std::collections::HashMap;

/// Turns at the end that stay whole: that is where the reasoning happens.
const KEEP_TURNS: usize = 2;
const SMALL: usize = 2000;

fn blocks(message: &Value) -> impl Iterator<Item = &Value> {
    message["content"].as_array().into_iter().flatten()
}

/// A turn begins at a user message that is more than tool results.
fn starts_turn(message: &Value) -> bool {
    let asked = message["content"].is_string() || blocks(message).any(|b| b["type"] != "tool_result");
    message["role"] == "user" && asked
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// Changes the body in place; says how many results were cut. Each one keeps its id: the API wants a result for every call.
pub fn prune(body: &mut Value) -> usize {
    let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) else { return 0 };
    let starts: Vec<usize> = messages.iter().enumerate().filter(|(_, m)| starts_turn(m)).map(|(i, _)| i).collect();
    if starts.len() <= KEEP_TURNS {
        return 0;
    }
    let old = &mut messages[..starts[starts.len() - KEEP_TURNS]];
    let calls = old.iter().flat_map(blocks).filter(|b| b["type"] == "tool_use");
    let names: HashMap<String, String> =
        calls.filter_map(|b| Some((b["id"].as_str()?.into(), b["name"].as_str()?.into()))).collect();
    let mut cut = 0;
    for block in old.iter_mut().filter(|m| m["role"] == "user").filter_map(|m| m["content"].as_array_mut()).flatten() {
        let text = text_of(&block["content"]);
        let size = text.chars().count();
        if block["type"] != "tool_result" || size <= SMALL {
            continue;
        }
        let name = block["tool_use_id"].as_str().and_then(|id| names.get(id)).map_or("tool", String::as_str);
        let first: String = text.trim().lines().next().unwrap_or_default().chars().take(120).collect();
        let preview = if first.is_empty() { first } else { format!(" · {first}") };
        block["content"] = json!(format!("[pruned: {name} · {size} chars{preview}]"));
        cut += 1;
    }
    cut
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `turns` turns, each with a tool that returned `size` characters.
    pub(crate) fn conversation(turns: usize, size: usize) -> Value {
        let turn = |n: usize| {
            [
                json!({"role": "user", "content": format!("ask {n}")}),
                json!({"role": "assistant", "content": [{"type": "tool_use", "id": format!("t{n}"), "name": "Read"}]}),
                json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": format!("t{n}"), "content": format!("line one\n{}", "x".repeat(size))}]}),
            ]
        };
        json!({"model": "m", "messages": (0..turns).flat_map(turn).collect::<Vec<_>>()})
    }

    #[test]
    fn old_big_results_become_one_line() {
        let mut body = conversation(3, 5000);
        assert_eq!(prune(&mut body), 1);
        let cut = &body["messages"][2]["content"][0];
        assert_eq!(
            (cut["tool_use_id"].as_str(), cut["content"].as_str()),
            (Some("t0"), Some("[pruned: Read · 5009 chars · line one]"))
        );
        assert!(body["messages"][5]["content"][0]["content"].as_str().unwrap().len() > 5000);
        assert_eq!(prune(&mut body), 0, "once");
    }

    #[test]
    fn small_results_and_short_conversations_stay() {
        for mut body in [conversation(3, 100), conversation(2, 5000), json!({"model": "m"})] {
            let before = body.clone();
            assert_eq!((prune(&mut body), &body), (0, &before));
        }
    }
}
