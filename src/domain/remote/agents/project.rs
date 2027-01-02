use super::{
    AgentGroup, AgentRow, AgentsSnapshot, MAX_AGENTS, MAX_MODEL, Names, ORPHAN_BAND, Role,
    SourceStatus,
    lookup::{Lookup, coordinator_index, family_of, ordered_agents, panes_with_role, state_of},
    sanitize,
};
use crate::domain::{
    agents::{COORDINATOR_BAND, Groups, Snapshot, label::is_worker, text},
    remote::chat::role_key,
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

    fn add(
        &mut self,
        agent: &'a Value,
        is_coord: bool,
        lookup: &Lookup<'_>,
        inputs: &'a Inputs<'a>,
        seen: &mut HashMap<String, usize>,
        names: &Names,
    ) {
        let owner = inputs.groups.owner(text(agent, "workspace_id"));
        let is_group = inputs.groups.order.iter().any(|o| o == owner);
        let role = role_for(agent, owner, is_coord, lookup);
        let band = band_for(inputs.groups, owner, is_coord, is_group);
        let id = stable_id(agent, seen);
        let row = make_row(id, agent, names, inputs, role, band, lookup);
        self.push(row, owner, is_coord, is_group);
    }

    fn finish(mut self) -> (Option<AgentRow>, Vec<AgentGroup>, Vec<AgentRow>) {
        let groups = self
            .order
            .iter()
            .filter_map(|owner| self.grouped.remove(owner))
            .collect();
        (self.coordinator, groups, self.others)
    }
}

pub(super) fn build(inputs: &Inputs<'_>) -> (AgentsSnapshot, Names) {
    let lookup = Lookup::new(inputs.data, inputs.groups);
    let names = Names::resolve(inputs.data, inputs.groups, &lookup);
    let ordered = ordered_agents(inputs.data, inputs.groups);
    let omitted = ordered.len().saturating_sub(MAX_AGENTS);
    let capped = &ordered[..ordered.len().min(MAX_AGENTS)];
    let coord_panes = panes_with_role(&inputs.data.panes, "coordinator");
    let coord_idx = coordinator_index(capped, &coord_panes, &lookup.worker_panes);
    let (mut collector, mut seen) = (Collector::default(), HashMap::new());
    for (idx, agent) in capped.iter().copied().enumerate() {
        collector.add(
            agent,
            coord_idx == Some(idx),
            &lookup,
            inputs,
            &mut seen,
            &names,
        );
    }
    let (coordinator, groups, others) = collector.finish();
    (
        AgentsSnapshot {
            rev: 0,
            captured_utc: inputs.now_utc,
            status: SourceStatus::Live,
            coordinator,
            groups,
            others,
            omitted,
            order_degraded: inputs.order_degraded,
        },
        names,
    )
}

pub(super) fn stable_id(agent: &Value, seen: &mut HashMap<String, usize>) -> String {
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

pub(super) fn role_for(agent: &Value, owner: &str, is_coord: bool, lookup: &Lookup<'_>) -> Role {
    if is_coord {
        Role::Coordinator
    } else if is_worker(agent, owner)
        || (text(&agent["tokens"], "role").is_empty()
            && lookup.worker_panes.contains(text(agent, "pane_id")))
    {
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
    names: &Names,
    inputs: &Inputs<'_>,
    role: Role,
    band: u8,
    lookup: &Lookup,
) -> AgentRow {
    let model = inputs
        .models
        .get(text(agent, "pane_id"))
        .map(|m| sanitize(m, MAX_MODEL))
        .filter(|m| !m.is_empty());
    let identity = names.panes.get(text(agent, "pane_id"));
    let name = identity.map_or("Agent", |(name, _)| name.as_str());
    AgentRow {
        seat: format!("{:016x}", role_key(agent, role, &id)),
        id,
        name: name.into(),
        task: super::task::line(agent, role, name, lookup),
        role,
        owner_name: identity
            .and_then(|(_, owner)| names.owners.get(owner))
            .cloned(),
        state: state_of(agent, inputs.asking),
        family: family_of(text(agent, "agent")),
        model,
        band,
    }
}
