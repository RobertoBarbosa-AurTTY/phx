//! The map of the subjects of the books. It takes two seconds to make, so it is kept until the books or the tests change.
use crate::python::{self, Part};
use crate::{Problem, because, library};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::Mutex;

const SCRIPT: &str = include_str!("../../../python/knowledge_graph.py");

type Times = [Option<SystemTime>; 2];
static LAST: Mutex<Option<(Times, Arc<Value>)>> = Mutex::const_new(None);

pub async fn read() -> Result<Arc<Value>, Problem> {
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
