use super::{HashSet, Paths, Row, stuck::AgentRow};
use crate::{
    domain::{agents::text, todo::follow::PANE},
    external::{agents::questions, status_file},
};
use serde::Deserialize;
use serde_json::Value;

pub(in crate::external::remote) struct Live {
    pub(super) panes: super::stuck::Panes,
    pub(super) questions: Option<Vec<(String, Row)>>,
}

impl Live {
    pub(in crate::external::remote) fn resolve(
        &mut self,
        mut names: crate::domain::remote::agents::Names,
    ) {
        for pane in &mut self.panes.rows {
            if let Some((name, owner)) = names.panes.remove(&pane.pane_id) {
                pane.name = name;
                pane.owner = owner;
            }
        }
        self.panes.owners = names.owners;
    }

    #[cfg(test)]
    pub(in crate::external::remote) fn read(
        paths: &Paths,
        agents: &mut [Value],
    ) -> Result<Self, String> {
        Self::poll(paths, agents, &questions::remote::Context::default())
    }

    pub(in crate::external::remote) fn poll(
        paths: &Paths,
        agents: &mut [Value],
        context: &questions::remote::Context,
    ) -> Result<Self, String> {
        let mut check = context.checks();
        let mut rows = Vec::new();
        let mut complete = true;
        let mut panes = Vec::new();
        for agent in agents {
            let pane = AgentRow::deserialize(&*agent).map_err(|e| e.to_string())?;
            match check.read(paths, agent) {
                Ok(list) if !list.is_empty() => {
                    agent["agent_status"] = "blocked".into();
                    let workspace = text(agent, "workspace_id");
                    rows.extend(list.into_iter().map(|q| question(&pane, workspace, &q)));
                }
                Ok(_) => {}
                Err(_) => complete = false,
            }
            panes.push(pane);
        }
        Ok(Self {
            panes: super::stuck::Panes {
                rows: panes,
                owners: std::collections::HashMap::new(),
            },
            questions: complete.then_some(rows),
        })
    }
}

fn question(pane: &AgentRow, workspace: &str, question: &str) -> (String, Row) {
    let label = if pane.name.is_empty() {
        &pane.pane_id
    } else {
        &pane.name
    };
    let source = status_file::filename(workspace).unwrap_or_else(|| format!("{}.md", pane.pane_id));
    let text = format!("{PANE}{question} -> {label}");
    let id = format!("{source}\0{text}");
    (
        pane.pane_id.clone(),
        Row {
            source,
            heading: label.clone(),
            text,
            display: String::new(),
            id,
            generation: None,
            paused: false,
        },
    )
}

pub(super) fn merge(
    open: &mut Vec<Row>,
    questions: Option<&Vec<(String, Row)>>,
    agents: Option<&super::stuck::Panes>,
) -> HashSet<String> {
    let panes: HashSet<_> = agents
        .into_iter()
        .flat_map(|a| &a.rows)
        .map(|p| &p.pane_id)
        .collect();
    let mut seen = HashSet::new();
    let mut ids: HashSet<_> = open.iter().map(|row| row.id.clone()).collect();
    for (pane, row) in questions.into_iter().flatten() {
        if !panes.contains(pane) {
            continue;
        }
        seen.insert(pane.clone());
        if ids.insert(row.id.clone()) {
            open.push(row.clone());
        }
    }
    seen
}
