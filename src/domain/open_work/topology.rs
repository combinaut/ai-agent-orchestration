use super::{Error, Failure, Git, Result};
use crate::domain::agents::Herdr;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, path::Path};

#[derive(Clone, Default, Serialize)]
pub(crate) struct Location {
    pub checkout: Option<String>,
    pub repo_root: Option<String>,
    pub gone: bool,
}
#[derive(Serialize)]
pub(crate) struct Workspace {
    pub id: String,
    pub label: String,
    pub owner: Option<String>,
    status: Value,
    #[serde(flatten)]
    pub tree: Location,
}
#[derive(Serialize)]
pub(crate) struct Work {
    pub workspaces: Vec<Workspace>,
    pub panes: Vec<PaneInfo>,
}
#[derive(Deserialize)]
struct Row {
    workspace_id: String,
    #[serde(default)]
    label: String,
    tokens: Option<Tokens>,
    #[serde(default)]
    agent_status: Value,
    worktree: Option<Tree>,
}
#[derive(Deserialize)]
struct Tree {
    checkout_path: Option<String>,
    repo_root: Option<String>,
}
#[derive(Deserialize)]
struct Tokens {
    owner: Option<String>,
    role: Option<String>,
}
#[derive(Deserialize)]
struct RawPane {
    workspace_id: Option<String>,
    pane_id: Option<String>,
    cwd: Option<String>,
    #[serde(default)]
    terminal_title_stripped: String,
    tokens: Option<Tokens>,
    #[serde(default)]
    agent: Value,
    #[serde(default)]
    agent_status: Value,
}
#[derive(Serialize)]
pub(crate) struct PaneInfo {
    pub workspace: Option<String>,
    pub pane: Option<String>,
    pub title: String,
    pub role: Option<String>,
    pub agent: Value,
    pub status: Value,
    pub cwd: Option<String>,
}
impl From<RawPane> for PaneInfo {
    fn from(t: RawPane) -> Self {
        Self {
            workspace: t.workspace_id,
            pane: t.pane_id,
            title: t.terminal_title_stripped,
            role: t.tokens.and_then(|v| v.role),
            agent: t.agent,
            status: t.agent_status,
            cwd: t.cwd,
        }
    }
}
impl Work {
    pub(crate) fn architect_area(&self, id: &str) -> Option<String> {
        use crate::domain::agents::{architect::Names, name_format::NameFormat};
        let label = &self.workspaces.iter().find(|w| w.id == id)?.label;
        Names::new(label, NameFormat::default())
            .ok()
            .map(|n| n.area)
    }
}

pub(crate) fn load(client: &impl Herdr, git: &impl Git) -> Result<Work> {
    load_with_roots(client, git, true)
}

pub(crate) fn load_with_roots(client: &impl Herdr, git: &impl Git, roots: bool) -> Result<Work> {
    let mut spaces = client.query(&["workspace", "list"])?;
    let mut terminals = client.query(&["pane", "list"])?;
    let rows: Vec<Row> = serde_json::from_value(spaces["workspaces"].take())?;
    let panes: Vec<RawPane> = serde_json::from_value(terminals["panes"].take())?;
    let mut first = HashMap::new();
    for pane in &panes {
        if let Some(id) = &pane.workspace_id {
            first.entry(id).or_insert(pane.cwd.as_deref());
        }
    }
    let mut cache = HashMap::new();
    let workspaces = rows
        .into_iter()
        .map(|row| {
            let cwd = first.get(&row.workspace_id).copied().flatten();
            workspace(row, cwd, git, &mut cache, roots)
        })
        .collect::<Result<_>>()?;
    Ok(Work {
        workspaces,
        panes: panes.into_iter().map(PaneInfo::from).collect(),
    })
}
fn workspace(
    row: Row,
    cwd: Option<&str>,
    git: &impl Git,
    cache: &mut HashMap<String, Location>,
    roots: bool,
) -> Result<Workspace> {
    let mut tree = row.worktree.map_or_default(|t| Location {
        checkout: t.checkout_path,
        repo_root: t.repo_root,
        gone: false,
    });
    if tree.repo_root.as_deref().is_none_or(str::is_empty)
        && let Some(path) = cwd.filter(|s| !s.is_empty())
    {
        tree = probe(path, git, cache, roots)?;
    }
    Ok(Workspace {
        id: row.workspace_id,
        label: row.label,
        owner: row.tokens.and_then(|t| t.owner),
        status: row.agent_status,
        tree,
    })
}
fn probe(
    path: &str,
    git: &impl Git,
    cache: &mut HashMap<String, Location>,
    roots: bool,
) -> Result<Location> {
    if let Some(tree) = cache.get(path) {
        return Ok(tree.clone());
    }
    let tree = checkout(path, git, roots).or_else(|error| missing(&error))?;
    cache.insert(path.into(), tree.clone());
    Ok(tree)
}
fn checkout(path: &str, git: &impl Git, roots: bool) -> std::result::Result<Location, Failure> {
    let top = git.query(path, &["rev-parse", "--show-toplevel"])?;
    if !roots {
        return Ok(Location {
            checkout: Some(top),
            ..Location::default()
        });
    }
    let common = git.query(
        path,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let root = Path::new(&common)
        .parent()
        .filter(|_| Path::new(&common).ends_with(".git"))
        .and_then(Path::to_str)
        .unwrap_or(&top)
        .to_owned();
    Ok(Location {
        checkout: Some(top),
        repo_root: Some(root),
        gone: false,
    })
}
fn missing(error: &Failure) -> Result<Location> {
    let text = error.detail.to_lowercase();
    let gone = error.gone()
        || text.contains("not a git repository: ")
        || text.contains("gitfile does not point to a valid repository");
    if !gone
        && !text.contains("not a git repository (or any of the parent directories")
        && !text.contains("not a git repository (or any parent up to mount point")
    {
        return Err(Error::Unavailable(error.detail.chars().take(200).collect()));
    }
    Ok(Location {
        gone,
        ..Location::default()
    })
}
