use super::{Result, list, name, owner, truthy};
use crate::domain::open_work::{Git, PaneInfo, Work, Workspace, owners};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub(crate) fn key(item: &Value, where_: &str) -> Result<String> {
    let valid = || {
        let repo = item["repo"].as_str()?;
        let (o, r) = repo.split_once('/')?;
        let branch = item["branch"].as_str()?;
        (owner(o) && name(r) && valid_branch(branch))
            .then(|| format!("{}:{branch}", repo.to_ascii_lowercase()))
    };
    valid().ok_or_else(|| format!("invalid repo or branch{where_}"))
}

fn valid_branch(branch: &str) -> bool {
    !branch.is_empty()
        && !branch.starts_with(['/', '.', '-'])
        && !branch.ends_with(['/', '.'])
        && !["//", "..", "/.", "@{"].iter().any(|s| branch.contains(s))
        && !branch
            .split('/')
            .any(|part| part.as_bytes().ends_with(b".lock"))
        && !branch
            .bytes()
            .any(|b| b <= b' ' || b == 127 || b"~^:?*[\\".contains(&b))
}

pub(super) fn keys(request: &Value) -> Result<Vec<String>> {
    list(&request["prs"], 30, "prs", "branches")?
        .iter()
        .enumerate()
        .map(|(i, item)| key(item, &format!(" at index {i}")))
        .collect()
}

#[derive(Clone, Copy)]
pub(crate) struct Candidate<'a> {
    rank: (bool, bool, usize),
    pub(crate) workspace: &'a Workspace,
    pub(crate) pane: &'a PaneInfo,
}

pub(crate) fn select<'a>(
    work: &'a Work,
    git: &impl Git,
    keys: &[String],
) -> HashMap<String, Candidate<'a>> {
    let ids = work
        .workspaces
        .iter()
        .map(|row| row.id.as_str())
        .collect::<HashSet<_>>();
    let mut panes = HashMap::<_, Vec<_>>::new();
    for (index, pane) in work.panes.iter().enumerate() {
        if let Some(id) = pane.workspace.as_deref() {
            panes.entry(id).or_default().push((index, pane));
        }
    }
    let mut heads = HashMap::new();
    let mut chosen = HashMap::new();
    for row in &work.workspaces {
        let Some(checkout) = row.tree.checkout.as_deref().filter(|s| !s.is_empty()) else {
            continue;
        };
        let key = heads
            .entry(checkout)
            .or_insert_with(|| owners::head(git, checkout).ok().flatten());
        if let Some(key) = key.as_ref().filter(|k| keys.contains(k))
            && let Some(rows) = panes.get(row.id.as_str())
        {
            choose(&mut chosen, key, row, rows, &ids);
        }
    }
    chosen
}

fn choose<'a>(
    chosen: &mut HashMap<String, Candidate<'a>>,
    key: &str,
    workspace: &'a Workspace,
    rows: &[(usize, &'a PaneInfo)],
    ids: &HashSet<&str>,
) {
    let worker = workspace
        .owner
        .as_deref()
        .is_some_and(|id| id != workspace.id && ids.contains(id));
    for &(index, pane) in rows {
        let rank = (!worker, !truthy(&pane.agent), index);
        if chosen.get(key).is_none_or(|old| rank < old.rank) {
            chosen.insert(
                key.to_owned(),
                Candidate {
                    rank,
                    workspace,
                    pane,
                },
            );
        }
    }
}

pub(crate) fn state(pane: &PaneInfo, asking: bool) -> Value {
    let label = if truthy(&pane.agent) {
        match (asking, pane.status.as_str()) {
            (true, _) | (_, Some("blocked")) => Some("waiting"),
            (_, status @ Some("working" | "idle" | "done")) => status,
            _ => None,
        }
    } else {
        None
    };
    json!({"state": label})
}

pub(crate) struct Focus<'a> {
    pub(crate) kind: &'static str,
    pub(crate) id: &'a str,
    pub(crate) pane: Option<&'a str>,
}

impl<'a> Candidate<'a> {
    pub(crate) fn focus(self, work: &'a Work) -> Result<Focus<'a>> {
        let owner = self
            .workspace
            .owner
            .as_ref()
            .filter(|id| **id != self.workspace.id)
            .and_then(|id| work.workspaces.iter().find(|row| &row.id == id));
        let (workspace, pane) = if let Some(row) = owner {
            (
                row,
                work.panes.iter().find(|pane| {
                    pane.workspace.as_ref() == Some(&row.id)
                        && pane.role.as_deref() == Some("architect")
                        && truthy(&pane.agent)
                }),
            )
        } else {
            (self.workspace, Some(self.pane))
        };
        let pane_id = pane.and_then(|pane| pane.pane.as_deref());
        let (kind, target) = if pane.is_some_and(|pane| truthy(&pane.agent)) {
            ("agent", pane_id)
        } else {
            ("workspace", Some(workspace.id.as_str()))
        };
        let id = target
            .filter(|s| valid_id(s))
            .ok_or("Herdr returned an invalid pane or workspace id")?;
        Ok(Focus {
            kind,
            id,
            pane: pane_id,
        })
    }
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":_-".contains(&b))
}

pub(crate) fn valid_app(app: &str) -> bool {
    (1..=64).contains(&app.len())
        && app.as_bytes()[0].is_ascii_alphanumeric()
        && app
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" ._-".contains(&b))
}
