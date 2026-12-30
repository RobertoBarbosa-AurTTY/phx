//! The shape every map has (`ui/src/lib/graph.ts`).
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Map<N> {
    pub nodes: Vec<N>,
    /// What is inside what: parent, child.
    pub tree: Vec<(usize, usize)>,
    /// What is related: a, b, strength from 0 to 1, why.
    pub same: Vec<(usize, usize, f64, Vec<String>)>,
}

impl<N> Default for Map<N> {
    fn default() -> Self {
        Self { nodes: vec![], tree: vec![], same: vec![] }
    }
}
