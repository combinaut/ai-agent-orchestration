use super::{Snapshot, Space, text};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) type Tags = BTreeMap<String, Workspace>;

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Workspace {
    label: String,
    cwd: String,
    terminal: String,
    owner: String,
    panes: BTreeMap<String, Pane>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Pane {
    cwd: String,
    terminal: String,
    role: String,
}

pub(crate) enum Update {
    Role(String, String),
    Owner(String, String),
}

impl Pane {
    fn capture(
        row: &serde_json::Value,
        canonical: &impl Fn(&str) -> Option<String>,
    ) -> Option<(String, Self)> {
        let id = text(row, "pane_id");
        let terminal = text(row, "terminal_id");
        if id.is_empty() || terminal.is_empty() {
            return None;
        }
        let cwd = canonical(text(row, "cwd"))?;
        let role = text(&row["tokens"], "role").to_owned();
        Some((
            id.to_owned(),
            Self {
                cwd,
                terminal: terminal.into(),
                role,
            },
        ))
    }
}

impl Workspace {
    fn capture(
        space: &Space,
        data: &Snapshot,
        canonical: &impl Fn(&str) -> Option<String>,
    ) -> Option<Self> {
        let label = space.label.as_ref()?.clone();
        let mut panes = BTreeMap::new();
        let mut anchor = None;
        for row in &data.panes {
            if text(row, "workspace_id") != space.workspace_id {
                continue;
            }
            let Some((id, pane)) = Pane::capture(row, canonical) else {
                continue;
            };
            anchor.get_or_insert_with(|| (pane.cwd.clone(), pane.terminal.clone()));
            panes.insert(id, pane);
        }
        let (mut cwd, terminal) = anchor?;
        if let Some(path) = space
            .worktree
            .as_ref()
            .and_then(|tree| tree.checkout_path.as_deref())
        {
            cwd = canonical(path)?;
        }
        Some(Self {
            label,
            cwd,
            terminal,
            owner: text(&space.tokens, "owner").into(),
            panes,
        })
    }

    fn restore_roles(&mut self, old: &Self, updates: &mut Vec<Update>) {
        for (pane, live) in &mut self.panes {
            let Some(saved) = old.panes.get(pane) else {
                continue;
            };
            if live.role.is_empty()
                && matches!(saved.role.as_str(), "architect" | "coordinator")
                && live.cwd == saved.cwd
                && live.terminal != saved.terminal
            {
                live.role.clone_from(&saved.role);
                updates.push(Update::Role(pane.clone(), live.role.clone()));
            }
        }
    }

    fn matches(&self, old: &Self) -> bool {
        self.label == old.label && self.cwd == old.cwd && self.terminal != old.terminal
    }
}

pub(crate) fn capture(data: &Snapshot, canonical: impl Fn(&str) -> Option<String>) -> Tags {
    data.workspaces
        .iter()
        .filter_map(|space| {
            Workspace::capture(space, data, &canonical)
                .map(|record| (space.workspace_id.clone(), record))
        })
        .collect()
}

pub(crate) fn restore(old: &Tags, current: &mut Tags) -> Vec<Update> {
    let mut updates = Vec::new();
    let matched = |id: &str| {
        current
            .get(id)
            .zip(old.get(id))
            .is_some_and(|(new, previous)| new.matches(previous))
    };
    let ids: Vec<_> = current.keys().filter(|id| matched(id)).cloned().collect();
    for id in &ids {
        if let Some(space) = current.get_mut(id) {
            space.restore_roles(&old[id], &mut updates);
        }
    }
    for id in &ids {
        let owner = &old[id].owner;
        if let Some(space) = current.get_mut(id)
            && space.owner.is_empty()
            && owner != id
            && ids.contains(owner)
        {
            space.owner.clone_from(owner);
            updates.push(Update::Owner(id.clone(), owner.clone()));
        }
    }
    updates
}
