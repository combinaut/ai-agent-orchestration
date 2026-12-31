use super::{AgentState, AiFamily, MAX_FAMILY, MAX_NAME, redact::redact_label, sanitize};
use crate::domain::agents::{
    Groups, Options, Snapshot,
    coordinator::coordinator,
    label::{Label, title},
    text,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub(super) struct Lookup<'a> {
    pub(super) worker_panes: HashSet<&'a str>,
    tabs: HashMap<&'a str, &'a str>,
    panes: HashMap<&'a str, &'a str>,
    spaces: HashMap<&'a str, &'a str>,
    options: Options<'a>,
}

impl<'a> Lookup<'a> {
    pub(super) fn new(data: &'a Snapshot, groups: &'a Groups) -> Self {
        let spaces = data
            .workspaces
            .iter()
            .map(|w| {
                let name = w
                    .label
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .unwrap_or(&w.workspace_id);
                (w.workspace_id.as_str(), name)
            })
            .collect();
        Self {
            worker_panes: panes_with_role(&data.panes, "worker"),
            tabs: labels(&data.tabs, "tab_id"),
            panes: labels(&data.panes, "pane_id"),
            spaces,
            options: Options::new(groups, "Text"),
        }
    }

    pub(super) fn workspace(&self, id: &str) -> Option<&str> {
        self.spaces.get(id).copied().filter(|v| *v != id)
    }

    pub(super) fn name(&self, agent: &Value, worker: bool) -> String {
        let ws = text(agent, "workspace_id");
        let vendor = text(agent, "agent");
        let fallback = title(if vendor.is_empty() { "Agent" } else { vendor });
        let workspace = self
            .workspace(ws)
            .map(redact_label)
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| fallback.clone());
        let safe_tab = redact_opt(self.tabs.get(text(agent, "tab_id")).copied());
        let safe_pane = redact_opt(self.panes.get(text(agent, "pane_id")).copied());
        let filtered = redact_agent_labels(agent);
        let raw = Label {
            agent: &filtered,
            tab: &safe_tab,
            pane: &safe_pane,
            workspace: &workspace,
            worker,
        }
        .render(&self.options);
        let cleaned = redact_label(&raw);
        let chosen = if cleaned.is_empty() {
            fallback.as_str()
        } else {
            cleaned.as_str()
        };
        sanitize(chosen, MAX_NAME)
    }
}

fn redact_opt(value: Option<&str>) -> String {
    value.map_or_default(redact_label)
}

fn redact_agent_labels(agent: &Value) -> Value {
    let mut copy = agent.clone();
    let Some(obj) = copy.as_object_mut() else {
        return copy;
    };
    for key in ["name", "title", "terminal_title", "terminal_title_stripped"] {
        if let Some(val) = obj.get(key).and_then(Value::as_str) {
            obj.insert(key.into(), Value::String(redact_label(val)));
        }
    }
    copy
}

fn labels<'a>(items: &'a [Value], key: &str) -> HashMap<&'a str, &'a str> {
    items
        .iter()
        .map(|v| (text(v, key), text(v, "label")))
        .collect()
}

pub(super) fn state_of(
    agent: &Value,
    asking: &HashSet<(Option<String>, Option<String>)>,
) -> AgentState {
    let ws = text(agent, "workspace_id");
    let pane = text(agent, "pane_id");
    if !ws.is_empty() && !pane.is_empty() && asking.contains(&(Some(ws.into()), Some(pane.into())))
    {
        return AgentState::Waiting;
    }
    match text(agent, "agent_status") {
        "working" => AgentState::Working,
        "blocked" => AgentState::Waiting,
        "error" => AgentState::Error,
        "done" => AgentState::Done,
        "idle" => AgentState::Idle,
        _ => AgentState::Unknown,
    }
}

pub(super) fn family_of(raw: &str) -> AiFamily {
    match raw.to_ascii_lowercase().as_str() {
        "claude" => AiFamily::Claude,
        "codex" | "gpt" => AiFamily::Codex,
        "gemini" | "agy" => AiFamily::Gemini,
        "pi" => AiFamily::Pi,
        "cursor" => AiFamily::Cursor,
        "" => AiFamily::Unknown,
        other => AiFamily::Other(sanitize(&title(other), MAX_FAMILY)),
    }
}

pub(super) fn ordered_agents<'a>(data: &'a Snapshot, groups: &'a Groups) -> Vec<&'a Value> {
    let rank: HashMap<&str, usize> = groups
        .spaces(data)
        .into_iter()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    let mut ordered: Vec<&Value> = data.agents.iter().collect();
    ordered.sort_by_key(|a| {
        rank.get(text(a, "workspace_id"))
            .copied()
            .unwrap_or(usize::MAX)
    });
    ordered
}

pub(super) fn panes_with_role<'a>(panes: &'a [Value], role: &str) -> HashSet<&'a str> {
    panes
        .iter()
        .filter(|p| text(&p["tokens"], "role") == role)
        .map(|p| text(p, "pane_id"))
        .filter(|id| !id.is_empty())
        .collect()
}

fn is_worker_agent(agent: &Value, worker_panes: &HashSet<&str>) -> bool {
    text(&agent["tokens"], "role") == "worker" || worker_panes.contains(text(agent, "pane_id"))
}

fn is_tagged_coordinator(
    agent: &Value,
    coord_panes: &HashSet<&str>,
    worker_panes: &HashSet<&str>,
) -> bool {
    if is_worker_agent(agent, worker_panes) {
        return false;
    }
    let pane = text(agent, "pane_id");
    text(&agent["tokens"], "role") == "coordinator"
        || (!pane.is_empty() && coord_panes.contains(pane))
}

pub(super) fn coordinator_index(
    agents: &[&Value],
    coord_panes: &HashSet<&str>,
    worker_panes: &HashSet<&str>,
) -> Option<usize> {
    agents
        .iter()
        .position(|a| is_tagged_coordinator(a, coord_panes, worker_panes))
        .or_else(|| {
            agents
                .iter()
                .position(|a| !is_worker_agent(a, worker_panes) && coordinator(a))
        })
}
