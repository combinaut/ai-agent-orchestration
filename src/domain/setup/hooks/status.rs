use super::Change;
use crate::domain::statusline::COMMAND;
use serde_json::Value;

pub(super) fn change(status: &Value) -> Option<Change> {
    match status["command"].as_str() {
        None | Some("" | "bash ~/.claude/statusline-command.sh") => Some(Change::Status),
        Some(COMMAND) if status.get("refreshInterval").is_none() => Some(Change::RefreshStatus),
        _ => None,
    }
}
