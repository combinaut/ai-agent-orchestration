use super::{MAX_NAME, Role, lookup::Lookup, project::role_for, safe_name};
use crate::domain::agents::{Groups, Snapshot, text};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Names {
    pub panes: HashMap<String, (String, String)>,
    pub owners: Owners,
}

#[derive(Default)]
pub(crate) struct Owners {
    leads: HashMap<String, String>,
    pub workspaces: HashMap<String, String>,
}

impl Owners {
    pub(crate) fn get(&self, id: &str) -> Option<&String> {
        self.leads.get(id).or_else(|| self.workspaces.get(id))
    }
}

impl Names {
    pub(super) fn resolve(data: &Snapshot, groups: &Groups, lookup: &Lookup) -> Self {
        let mut names = Self::default();
        for space in &data.workspaces {
            if let Some(label) = space.label.as_ref().filter(|s| *s != &space.workspace_id) {
                names
                    .owners
                    .workspaces
                    .insert(space.workspace_id.clone(), safe_name(label, "", MAX_NAME));
            }
        }
        for agent in &data.agents {
            let ws = text(agent, "workspace_id");
            let group = groups.owner(ws);
            let role = role_for(agent, group, false, lookup);
            let name = lookup.name(agent, role == Role::Worker);
            let tagged = text(&agent["tokens"], "owner");
            let owner = if group == ws { tagged } else { group };
            if role == Role::Architect && !ws.is_empty() {
                names
                    .owners
                    .leads
                    .entry(ws.to_owned())
                    .or_insert_with(|| name.clone());
            }
            names
                .panes
                .insert(text(agent, "pane_id").into(), (name, owner.into()));
        }
        names
    }
}
