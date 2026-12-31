use super::{AgentState, AiFamily, MAX_FAMILY, MAX_NAME, sanitize};
use crate::domain::agents::{
    Groups, Options, Snapshot,
    label::{Label, title},
    text,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub(super) struct Lookup<'a> {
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
            tabs: labels(&data.tabs, "tab_id"),
            panes: labels(&data.panes, "pane_id"),
            spaces,
            options: Options::new(groups, "Text"),
        }
    }

    pub(super) fn name(&self, agent: &Value, worker: bool) -> String {
        let ws = text(agent, "workspace_id");
        let vendor = text(agent, "agent");
        let fallback = title(if vendor.is_empty() { "Agent" } else { vendor });
        let workspace = self
            .spaces
            .get(ws)
            .copied()
            .filter(|v| *v != ws && is_safe_label(v))
            .unwrap_or(&fallback);
        let safe_tab = safe_text(self.tabs.get(text(agent, "tab_id")).copied());
        let safe_pane = safe_text(self.panes.get(text(agent, "pane_id")).copied());
        let filtered = filter_agent_labels(agent);
        let raw = Label {
            agent: &filtered,
            tab: safe_tab,
            pane: safe_pane,
            workspace,
            worker,
        }
        .render(&self.options);
        let chosen = if is_safe_label(&raw) {
            raw.as_str()
        } else {
            fallback.as_str()
        };
        sanitize(chosen, MAX_NAME)
    }
}

const SECRET_PREFIXES: &[&str] = &[
    "sk-",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "aiza",
    "akia",
    "bearer",
    "basic",
    "-----begin",
];

fn safe_text(value: Option<&str>) -> &str {
    value.filter(|v| is_safe_label(v)).unwrap_or("")
}

fn is_safe_label(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('~')
        || trimmed.contains(['/', '\\', '='])
        || (trimmed.contains('@') && trimmed.contains([':', '.']))
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    !lower.split_whitespace().any(|word| {
        SECRET_PREFIXES
            .iter()
            .any(|prefix| word.starts_with(prefix))
    })
}

fn filter_agent_labels(agent: &Value) -> Value {
    let mut copy = agent.clone();
    let Some(obj) = copy.as_object_mut() else {
        return copy;
    };
    for key in ["name", "title", "terminal_title", "terminal_title_stripped"] {
        let unsafe_val = obj
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|v| !is_safe_label(v));
        if unsafe_val {
            obj.insert(key.into(), Value::String(String::new()));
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
    let mut indexed: Vec<(usize, usize, &Value)> = data
        .agents
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let pos = rank
                .get(text(a, "workspace_id"))
                .copied()
                .unwrap_or(usize::MAX);
            (pos, i, a)
        })
        .collect();
    indexed.sort_by_key(|(pos, i, _)| (*pos, *i));
    indexed.into_iter().map(|(_, _, a)| a).collect()
}
