use super::{MAX_NAME, Role, clean_text, lookup::Lookup, sanitize};
use crate::domain::agents::{
    label::{is_identifier, terminal_title},
    text,
};
use serde_json::Value;

const MAX_TASK: usize = 96;

pub(super) fn line(agent: &Value, role: Role, name: &str, lookup: &Lookup) -> Option<String> {
    let raw = match role {
        Role::Worker => description(lookup.workspace(text(agent, "workspace_id"))?),
        Role::Architect | Role::Coordinator => terminal_title(agent),
    };
    let task = clean_task(raw, name)?;
    let labels = [text(agent, "name"), text(agent, "agent"), "Claude Code"];
    if is_identifier(agent, raw.trim())
        || labels.iter().any(|s| task.eq_ignore_ascii_case(s.trim()))
    {
        return None;
    }
    Some(task)
}

pub(crate) fn clean_task(raw: &str, name: &str) -> Option<String> {
    let task = clean_text(raw.trim(), MAX_TASK);
    if task.is_empty() || sanitize(&task, MAX_NAME).eq_ignore_ascii_case(name.trim()) {
        return None;
    }
    Some(task)
}

fn description(label: &str) -> &str {
    let Some((prefix, rest)) = label.trim_start().split_once(" ·") else {
        return label;
    };
    let number = prefix
        .strip_prefix("PR ")
        .or_else(|| prefix.strip_prefix('#'));
    if (rest.is_empty() || rest.starts_with(' '))
        && number.is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
    {
        return rest;
    }
    label
}
