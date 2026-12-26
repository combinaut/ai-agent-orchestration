use std::{fmt, path::Path};

use regex::Regex;
use serde_json::Value;

use super::{Action, Facts, hook_failure::supports_block};
pub(super) mod agy;
pub(super) mod codex;
mod status;
mod validation;
pub(super) use validation::settings;
pub(super) use validation::{claude_refusal, refusal};
pub(super) mod legacy;
pub(super) use legacy::outdated;
pub(crate) use legacy::scripts;

mod events;
pub(super) use events::EVENT_COMMAND;
pub(crate) use events::EVENTS;
pub(super) const SESSION: &str = "orch update hook || true";
pub(crate) use codex::codex_command;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Session,
    ClaudeEvent(&'static str, &'static str),
    Guard(String),
    RefreshGuard(String),
    Status,
    RefreshStatus,
    Allow(String),
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Session => write!(f, "SessionStart {SESSION}"),
            Self::ClaudeEvent(event, "") => write!(f, "{event} {EVENT_COMMAND}"),
            Self::ClaudeEvent(event, matcher) => write!(f, "{event} {matcher} {EVENT_COMMAND}"),
            Self::Guard(cmd) => write!(f, "PreToolUse Bash {cmd}"),
            Self::RefreshGuard(cmd) => write!(f, "replace PreToolUse Bash {cmd}"),
            Self::Status => write!(f, "statusLine {}", crate::domain::statusline::COMMAND),
            Self::RefreshStatus => write!(
                f,
                "statusLine refreshInterval {}",
                crate::domain::statusline::REFRESH_SECONDS
            ),
            Self::Allow(rule) => write!(f, "permissions.allow {rule}"),
        }
    }
}

pub(crate) fn quote(path: &Path) -> String {
    shlex::try_quote(&path.to_string_lossy())
        .map_or_else(|_| "''".into(), std::borrow::Cow::into_owned)
}

fn list(value: &Value) -> Option<&[Value]> {
    if value.is_null() {
        Some(&[])
    } else {
        value.as_array().map(Vec::as_slice)
    }
}

pub(super) fn bash(matcher: &str) -> bool {
    matches!(matcher, "" | "*")
        || matcher.split(['|', ',', ' ']).any(|s| s == "Bash")
        || Regex::new(matcher).is_ok_and(|re| re.is_match("Bash"))
}

#[derive(Clone, Copy)]
enum Event {
    Session,
    Bash,
}

impl Event {
    fn key(self) -> &'static str {
        match self {
            Self::Session => "SessionStart",
            Self::Bash => "PreToolUse",
        }
    }

    fn applies(self, matcher: &Value) -> Option<bool> {
        if matches!(self, Self::Session) || matcher.is_null() {
            return Some(true);
        }
        matcher.as_str().map(bash)
    }
}

fn commands(event: Event, group: &Value) -> Option<Vec<&str>> {
    group.as_object()?;
    let applies = event.applies(&group["matcher"])?;
    let hooks = list(&group["hooks"])?;
    if !hooks.iter().all(Value::is_object) {
        return None;
    }
    if !applies {
        return Some(Vec::new());
    }
    Some(hooks.iter().filter_map(|h| h["command"].as_str()).collect())
}

fn event_commands(hooks: &Value, event: Event) -> Option<Vec<&str>> {
    let groups = list(&hooks[event.key()])?
        .iter()
        .map(|group| commands(event, group))
        .collect::<Option<Vec<_>>>()?;
    Some(groups.into_iter().flatten().collect())
}

pub(super) fn guard_command(facts: &Facts) -> String {
    let exe = quote(&facts.layout.executable);
    format!("ORCH_CONFIG={} {exe} guard", quote(&facts.settings.path))
}

fn needs_defaults(groups: &[Value], guard: &str) -> bool {
    groups
        .iter()
        .filter(|g| g["matcher"] == "Bash")
        .filter_map(|g| g["hooks"].as_array())
        .flatten()
        .any(|h| {
            h["command"] == guard && (h.get("onFailure").is_none() || h.get("timeout").is_none())
        })
}

fn hook_changes(hooks: &Value, facts: &Facts) -> Option<Vec<Change>> {
    if !(hooks.is_null() || hooks.is_object()) {
        return None;
    }
    let sessions = event_commands(hooks, Event::Session)?;
    let guards = event_commands(hooks, Event::Bash)?;
    let guard = guard_command(facts);
    let mut edits = Vec::new();
    if !sessions.contains(&SESSION) {
        edits.push(Change::Session);
    }
    if guards.iter().any(|cmd| outdated(cmd, &guard))
        || supports_block(facts) && needs_defaults(list(&hooks["PreToolUse"])?, &guard)
    {
        edits.push(Change::RefreshGuard(guard));
    } else if !guards.iter().any(|cmd| validation::has_guard(cmd, &guard)) {
        edits.push(Change::Guard(guard));
    }
    events::events(hooks, &mut edits)?;
    Some(edits)
}

fn permissions(value: &Value, claude: &Path) -> Vec<Change> {
    if !(value.is_null() || value.is_object()) {
        return vec![];
    }
    let Some(allow) = list(&value["allow"]) else {
        return vec![];
    };
    let existing: std::collections::BTreeSet<_> = allow.iter().filter_map(Value::as_str).collect();
    let bind =
        |dir: &str| format!("Bash(orch bind-self --output {dir}/coordinator/watchers/bindings/*)");
    [
        bind("~/.claude"),
        bind(&claude.to_string_lossy()),
        "Bash(heavy-slot stop *)".into(),
    ]
    .into_iter()
    .filter(|rule| !existing.contains(rule.as_str()))
    .map(Change::Allow)
    .collect()
}

fn changes(settings: &Value, facts: &Facts) -> Option<Vec<Change>> {
    settings.as_object()?;
    let mut edits = hook_changes(&settings["hooks"], facts)?;
    edits.extend(status::change(&settings["statusLine"]));
    edits.extend(permissions(
        &settings["permissions"],
        &facts.layout.claude(),
    ));
    Some(edits)
}

pub(super) fn merge(facts: &Facts, out: &mut Vec<Action>) {
    let path = facts.layout.claude_settings();
    let Ok(value) = settings(facts, &path) else {
        return;
    };
    let Some(edits) = changes(&value, facts) else {
        return;
    };
    if edits.is_empty() {
        return;
    }
    if facts.entries.contains_key(&path) {
        out.push(Action::Backup(path.clone()));
    }
    out.extend(edits.into_iter().map(|e| Action::Merge(path.clone(), e)));
}
