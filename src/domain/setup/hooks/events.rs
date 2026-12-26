use super::{Change, Value, list};
pub(crate) const EVENTS: [(&str, &str); 9] = [
    ("PreToolUse", "AskUserQuestion"),
    ("PostToolUse", "AskUserQuestion"),
    ("PostToolUseFailure", "AskUserQuestion"),
    ("PermissionDenied", "AskUserQuestion"),
    ("UserPromptSubmit", ""),
    ("Stop", ""),
    ("StopFailure", ""),
    ("SessionEnd", ""),
    ("SessionStart", ""),
];
pub(crate) const EVENT_COMMAND: &str = "orch claude-event || true";
pub(super) fn events(hooks: &Value, edits: &mut Vec<Change>) -> Option<()> {
    for (event, matcher) in EVENTS {
        let groups = list(&hooks[event])?;
        if !groups.iter().any(|group| {
            group["matcher"].as_str().unwrap_or_default() == matcher
                && group["hooks"]
                    .as_array()
                    .is_some_and(|hooks| hooks.iter().any(|hook| hook["command"] == EVENT_COMMAND))
        }) {
            edits.push(Change::ClaudeEvent(event, matcher));
        }
    }
    Some(())
}
