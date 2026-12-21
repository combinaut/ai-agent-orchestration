mod colors;
mod order;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
pub(crate) struct Snapshot {
    pub workspaces: Vec<Space>,
    pub panes: Vec<Value>,
    #[serde(default)]
    pub agents: Vec<Value>,
    #[serde(default)]
    pub tabs: Vec<Value>,
}
#[derive(Deserialize)]
pub(crate) struct Space {
    pub workspace_id: String,
    pub label: Option<String>,
    pub worktree: Option<Tree>,
    #[serde(default)]
    pub tokens: Value,
}
#[derive(Deserialize)]
pub(crate) struct Tree {
    pub is_linked_worktree: bool,
    pub repo_key: String,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct Groups {
    pub order: Vec<String>,
    pub pinned: Vec<String>,
    pub owners: BTreeMap<String, String>,
    pub options: BTreeMap<String, Value>,
    pub colors: BTreeMap<String, String>,
    pub chosen_colors: Option<BTreeSet<String>>,
}
pub(crate) fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

mod activity;
mod options;
pub(crate) use activity::Activity;
pub(crate) use colors::SWATCHES;
pub(crate) use options::Options;
