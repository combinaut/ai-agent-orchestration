use super::{HashSet, Paths, Reading, Row, stuck::AgentRow};
use crate::{
    domain::{agents::text, todo::follow::PANE},
    external::{agents::questions, status_file},
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Default)]
pub(in crate::external::remote) struct PaneChecks {
    next: usize,
    cancelled: questions::remote::Cancellations,
}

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
        Self::poll(
            paths,
            agents,
            &questions::remote::Context::default(),
            &mut PaneChecks::default(),
        )
    }

    pub(in crate::external::remote) fn poll(
        paths: &Paths,
        agents: &mut [Value],
        context: &questions::remote::Context,
        state: &mut PaneChecks,
    ) -> Result<Self, String> {
        let mut checks = context.checks(&mut state.cancelled);
        let start = state.next.min(agents.len());
        let mut answers = Vec::with_capacity(agents.len());
        for i in (start..agents.len()).chain(0..start) {
            let before = checks.remaining();
            answers.push(checks.read(paths, &agents[i]));
            if checks.remaining() < before {
                state.next = i + 1;
            }
        }
        answers.rotate_right(start);
        Self::assemble(agents, answers)
    }

    fn assemble(
        agents: &mut [Value],
        answers: Vec<std::io::Result<Vec<String>>>,
    ) -> Result<Self, String> {
        let mut rows = Vec::new();
        let mut complete = true;
        let mut panes = Vec::new();
        for (agent, answer) in agents.iter_mut().zip(answers) {
            let pane = AgentRow::deserialize(&*agent).map_err(|e| e.to_string())?;
            match answer {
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
                owners: crate::domain::remote::agents::Owners::default(),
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

impl super::Readings {
    pub(in crate::external::remote) fn resolve_owners(
        &self,
        snap: &mut crate::domain::remote::prs::PrsSnapshot,
    ) {
        let roster = &self.roster.agents;
        if snap.items.iter().any(|item| !item.owner.is_empty())
            && let Reading::Stale { since, .. } | Reading::Unavailable(since) = roster
        {
            snap.failures.push(("PR owners", *since));
        }
        for item in snap.items.iter_mut().filter(|item| !item.owner.is_empty()) {
            let label = roster
                .last()
                .and_then(|panes| panes.owners.get(&item.owner));
            item.owner = label.cloned().unwrap_or_else(|| "Owner unavailable".into());
        }
    }
}
