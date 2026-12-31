//! The map of what is known: the user's rules and the subjects of the books. Those of the books take two seconds to make, so they are kept until the books or the tests change.
use crate::python::{self, Part};
use crate::{Problem, because, library};
use phx_base::paths;
use phx_domain::rules::{self, Rule, Scope};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::Mutex;

const SCRIPT: &str = include_str!("../../../python/knowledge_graph.py");

type Times = [Option<SystemTime>; 2];
static LAST: Mutex<Option<(Times, Arc<Value>)>> = Mutex::const_new(None);

pub async fn read() -> Result<Value, Problem> {
    let mut map = books().await?.as_ref().clone();
    add(&mut map, &rules::all());
    Ok(map)
}

/// After the books, so that their places do not change.
fn add(map: &mut Value, rules: &[Rule]) {
    let list = |map: &Value, name: &str| map[name].as_array().cloned().unwrap_or_default();
    let (mut nodes, mut tree) = (list(map, "nodes"), list(map, "tree"));
    let root = nodes.len();
    if rules.is_empty() {
        return;
    }
    let node = |title: &str, depth: u8, text: &str| json!({"title": title, "book": root, "depth": depth, "from": 0, "to": 0, "text": text, "tested": 0, "right": 0});
    let mut top = node("Suas regras", 0, "O que você ensinou: vale para todos os modelos.");
    top["scope"] = "".into();
    nodes.push(top);
    for rule in rules {
        let mut one = node(&rule.text, 1, &rule.text);
        one["path"] = paths::tilde(&rule.file).into();
        one["scope"] = match &rule.scope {
            Scope::All => "todos os projetos".into(),
            Scope::Language(name) => format!("ao escrever {name}").into(),
            Scope::Project(folder) => format!("só em {}", paths::tilde(folder)).into(),
        };
        tree.push(json!([root, nodes.len()]));
        nodes.push(one);
    }
    map["nodes"] = nodes.into();
    map["tree"] = tree.into();
}

async fn books() -> Result<Arc<Value>, Problem> {
    let index = library::index();
    let evals = index.with_file_name("evals.jsonl");
    let times = [&index, &evals].map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok());
    if times[0].is_none() || !Part::Knowledge.installed() {
        return Ok(Arc::new(json!({"nodes": [], "tree": [], "same": []})));
    }
    let mut last = LAST.lock().await;
    if let Some((of, map)) = &*last
        && *of == times
    {
        return Ok(map.clone());
    }
    let failed = "Não consegui montar o mapa dos livros.";
    let mut script = Part::Knowledge.script(SCRIPT);
    script.arg(&index).arg(&evals);
    let out = python::output(script, Duration::from_secs(60)).await.map_err(because(failed))?;
    let map: Arc<Value> = Arc::new(serde_json::from_slice(&out).map_err(because(failed))?);
    *last = Some((times, map.clone()));
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_come_after_the_books() {
        let mut map = json!({"nodes": [{"title": "DDIA"}], "tree": [], "same": []});
        add(&mut map, &[]);
        assert_eq!(map["nodes"].as_array().unwrap().len(), 1);
        let rule = |scope| Rule { id: "a".into(), scope, text: "Pull first.".into(), file: "/r/a.md".into() };
        add(&mut map, &[rule(Scope::All), rule(Scope::Project("/w/app".into()))]);
        assert_eq!(map["tree"], json!([[1, 2], [1, 3]]));
        assert_eq!((&map["nodes"][2]["book"], &map["nodes"][3]["scope"]), (&json!(1), &json!("só em /w/app")));
    }
}
