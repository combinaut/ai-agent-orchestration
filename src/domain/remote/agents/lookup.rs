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
            .filter(|v| *v != ws)
            .unwrap_or(&fallback);
        let raw = Label {
            agent,
            tab: self.tabs.get(text(agent, "tab_id")).copied().unwrap_or(""),
            pane: self
                .panes
                .get(text(agent, "pane_id"))
                .copied()
                .unwrap_or(""),
            workspace,
            worker,
        }
        .render(&self.options);
        sanitize(&raw, MAX_NAME)
    }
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
    if !ws.is_empty()
        && !pane.is_empty()
        && asking.contains(&(Some(ws.into()), Some(pane.into())))
    {
        return AgentState::Waiting;
    }
    match text(agent, "agent_status") {
        "working" => AgentState::Working,
        "blocked" => AgentState::Waiting,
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
