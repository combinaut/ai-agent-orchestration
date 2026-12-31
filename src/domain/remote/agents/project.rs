use super::{
    AgentGroup, AgentRow, AgentsSnapshot, MAX_AGENTS, MAX_MODEL, ORPHAN_BAND, Role, SourceStatus,
    lookup::{Lookup, family_of, ordered_agents, state_of},
    sanitize,
};
use crate::domain::agents::{
    COORDINATOR_BAND, Groups, Snapshot, coordinator::coordinator, label::is_worker, text,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub(super) struct Inputs<'a> {
    pub data: &'a Snapshot,
    pub groups: &'a Groups,
    pub models: &'a HashMap<String, String>,
    pub asking: &'a HashSet<(Option<String>, Option<String>)>,
    pub now_utc: u64,
    pub order_degraded: bool,
}

#[derive(Default)]
struct Collector<'a> {
    coordinator: Option<AgentRow>,
    grouped: HashMap<&'a str, AgentGroup>,
    order: Vec<&'a str>,
    others: Vec<AgentRow>,
}

impl<'a> Collector<'a> {
    fn push(&mut self, row: AgentRow, owner: &'a str, is_coord: bool, is_group: bool) {
        if is_coord && self.coordinator.is_none() {
            self.coordinator = Some(row);
            return;
        }
        if !is_group {
            self.others.push(row);
            return;
        }
        let entry = self.grouped.entry(owner).or_insert_with(|| {
            self.order.push(owner);
            AgentGroup {
                band: row.band,
                architect: None,
                workers: Vec::new(),
            }
        });
        if row.role == Role::Architect && entry.architect.is_none() {
            entry.architect = Some(row);
        } else {
            entry.workers.push(row);
        }
    }

    fn finish(mut self) -> (Option<AgentRow>, Vec<AgentGroup>, Vec<AgentRow>) {
        let groups = self
            .order
            .into_iter()
            .filter_map(|owner| {
                let mut group = self.grouped.remove(owner)?;
                if let Some(arch) = &group.architect {
                    set_owner_names(&mut group.workers, &arch.name);
                }
                Some(group)
            })
            .collect();
        (self.coordinator, groups, self.others)
    }
}

pub(super) fn build(inputs: &Inputs<'_>) -> AgentsSnapshot {
    let lookup = Lookup::new(inputs.data, inputs.groups);
    let coord_panes = coordinator_panes(&inputs.data.panes);
    let ordered = ordered_agents(inputs.data, inputs.groups);
    let omitted = ordered.len().saturating_sub(MAX_AGENTS);
    let mut collector = Collector::default();
    let mut seen = HashMap::new();
    for agent in ordered.into_iter().take(MAX_AGENTS) {
        let ws = text(agent, "workspace_id");
        let owner = inputs.groups.owner(ws);
        let is_coord = collector.coordinator.is_none() && is_coordinator(agent, &coord_panes);
        let is_group = inputs.groups.order.iter().any(|o| o == owner);
        let role = role_for(agent, owner, is_coord);
        let band = band_for(inputs.groups, owner, is_coord, is_group);
        let id = stable_id(agent, &mut seen);
        let row = make_row(id, agent, &lookup, inputs, role, band);
        collector.push(row, owner, is_coord, is_group);
    }
    let (coordinator, groups, others) = collector.finish();
    AgentsSnapshot {
        rev: 0,
        captured_utc: inputs.now_utc,
        status: SourceStatus::Live,
        coordinator,
        groups,
        others,
        omitted,
        order_degraded: inputs.order_degraded,
    }
}

fn coordinator_panes(panes: &[Value]) -> HashSet<&str> {
    panes
        .iter()
        .filter(|p| text(&p["tokens"], "role") == "coordinator")
        .map(|p| text(p, "pane_id"))
        .filter(|id| !id.is_empty())
        .collect()
}

fn is_coordinator(agent: &Value, coord_panes: &HashSet<&str>) -> bool {
    if text(&agent["tokens"], "role") == "worker" {
        return false;
    }
    let pane = text(agent, "pane_id");
    (!pane.is_empty() && coord_panes.contains(pane)) || coordinator(agent)
}

fn stable_id(agent: &Value, seen: &mut HashMap<String, usize>) -> String {
    let pane = text(agent, "pane_id");
    let base = if pane.is_empty() {
        format!(
            "ws:{}:{}:{}",
            text(agent, "workspace_id"),
            text(agent, "tab_id"),
            text(agent, "name")
        )
    } else {
        format!("pane:{pane}")
    };
    let count = seen.entry(base.clone()).or_insert(0);
    *count += 1;
    let material = if *count == 1 {
        base
    } else {
        format!("{base}#{count}")
    };
    let digest = Sha256::digest(material.as_bytes());
    let num = u64::from_be_bytes(digest[..8].try_into().unwrap_or_default());
    format!("a{num:016x}")
}

fn role_for(agent: &Value, owner: &str, is_coord: bool) -> Role {
    if is_coord {
        Role::Coordinator
    } else if is_worker(agent, owner) {
        Role::Worker
    } else {
        Role::Architect
    }
}

fn band_for(groups: &Groups, owner: &str, is_coord: bool, is_group: bool) -> u8 {
    let raw = if is_coord {
        COORDINATOR_BAND
    } else if is_group {
        groups.band(owner)
    } else {
        usize::from(ORPHAN_BAND)
    };
    u8::try_from(raw).unwrap_or(ORPHAN_BAND)
}

fn make_row(
    id: String,
    agent: &Value,
    lookup: &Lookup<'_>,
    inputs: &Inputs<'_>,
    role: Role,
    band: u8,
) -> AgentRow {
    let model = inputs
        .models
        .get(text(agent, "pane_id"))
        .map(|m| sanitize(m, MAX_MODEL))
        .filter(|m| !m.is_empty());
    AgentRow {
        id,
        name: lookup.name(agent, role == Role::Worker),
        role,
        owner_name: None,
        state: state_of(agent, inputs.asking),
        family: family_of(text(agent, "agent")),
        model,
        band,
    }
}

fn set_owner_names(workers: &mut [AgentRow], arch_name: &str) {
    for worker in workers {
        worker.owner_name = Some(arch_name.to_owned());
    }
}
