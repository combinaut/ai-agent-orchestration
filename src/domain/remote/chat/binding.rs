#[cfg(test)]
mod tests;
use super::opaque;
use crate::domain::{
    agents::{Snapshot, text},
    remote::agents::{self, AgentState, AgentsSnapshot, Role},
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Runtime {
    Claude,
    Codex,
    Agy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Binding {
    pub agent: String,
    pub role: u64,
    pub generation: u64,
    pub session: String,
    pub runtime: Runtime,
    pub state: AgentState,
}

pub(crate) fn roster(raw: &Snapshot, snap: &AgentsSnapshot) -> HashMap<String, Binding> {
    let mut seen = HashSet::new();
    let mut entries = HashMap::new();
    for agent in &raw.agents {
        let pane = text(agent, "pane_id");
        if pane.is_empty() {
            continue;
        }
        let id = agents::pane_id(agent);
        if !seen.insert(pane) {
            entries.remove(&id);
            continue;
        }
        let Some(row) = snap.all_rows().find(|r| r.id == id) else {
            continue;
        };
        if let Some(mut binding) = bind(agent, row) {
            let owner = raw
                .workspaces
                .iter()
                .find(|w| w.workspace_id == text(agent, "workspace_id"))
                .map_or("", |w| text(&w.tokens, "owner"));
            binding.generation = opaque(&format!("{}:{owner}", binding.generation));
            entries.insert(id, binding);
        }
    }
    entries
}

fn bind(agent: &serde_json::Value, row: &agents::AgentRow) -> Option<Binding> {
    let workspace = text(agent, "workspace_id");
    let sid = text(&agent["agent_session"], "value");
    if workspace.is_empty() || sid.is_empty() || sid.len() > 128 || !sid.bytes().all(safe) {
        return None;
    }
    let runtime = match text(agent, "agent") {
        "claude" => Runtime::Claude,
        "codex" => Runtime::Codex,
        "agy" | "gemini" => Runtime::Agy,
        _ => return None,
    };
    let role = role_key(agent, row.role, &row.id);
    Some(Binding {
        agent: row.id.clone(),
        role,
        session: sid.into(),
        runtime,
        state: row.state,
        generation: opaque(&format!("{role}:{runtime:?}:{sid}:{}", row.id)),
    })
}

pub(crate) fn role_key(agent: &serde_json::Value, role: Role, id: &str) -> u64 {
    let role = if role == Role::Architect && crate::domain::agents::coordinator::coordinator(agent)
    {
        Role::Coordinator
    } else {
        role
    };
    let name = text(agent, "name");
    let key = match role {
        Role::Worker if name.trim().is_empty() => format!("pane:{id}"),
        Role::Worker => format!("name:{name}"),
        _ => String::new(),
    };
    opaque(&format!(
        "{:?}:{role:?}:{key:?}",
        text(agent, "workspace_id")
    ))
}

pub(crate) fn ambiguous(raw: &Snapshot, snap: &AgentsSnapshot) -> HashSet<u64> {
    let mut seen = HashSet::new();
    let mut duplicates = HashSet::new();
    for a in &raw.agents {
        let id = agents::pane_id(a);
        let Some(row) = snap.all_rows().find(|r| r.id == id) else {
            continue;
        };
        let role = role_key(a, row.role, &row.id);
        if !seen.insert(role) {
            duplicates.insert(role);
        }
    }
    duplicates
}
fn safe(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')
}

impl Binding {
    pub(crate) fn status(&self) -> &'static str {
        match self.state {
            AgentState::Working => "Working…",
            AgentState::Waiting => "Waiting for input",
            AgentState::Error => "Error",
            AgentState::Idle => "Idle",
            AgentState::Done => "Done",
            AgentState::Unknown => "Status unavailable",
        }
    }
}

#[test]
fn known_runtimes_bind_only_to_safe_sessions() {
    use crate::domain::remote::agents::{AgentRow, AiFamily};
    use serde_json::json;
    let row = AgentRow {
        id: "a".into(),
        seat: String::new(),
        name: "N".into(),
        role: Role::Worker,
        family: AiFamily::Unknown,
        state: AgentState::Working,
        owner_name: None,
        task: None,
        band: 1,
        model: None,
    };
    for runtime in ["claude", "codex", "agy"] {
        let raw =
            |sid: &str| json!({"workspace_id":"w","agent":runtime,"agent_session":{"value":sid}});
        assert!(bind(&raw("sid"), &row).is_some(), "{runtime}");
        assert!(bind(&raw("../other"), &row).is_none());
    }
}
