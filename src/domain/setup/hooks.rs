use std::{fmt, path::Path};

use regex::Regex;
use serde_json::Value;

use super::{Action, Facts};

const SESSION: &str = "bash ~/.claude/hooks/orch-update-check.sh";
const GUARD: &str = "python3 ~/.claude/hooks/guard-bash.py";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Session,
    Guard(String),
    RefreshGuard(String),
    Status,
    Allow(String),
}
impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Session => write!(f, "SessionStart {SESSION}"),
            Self::Guard(cmd) => write!(f, "PreToolUse Bash {cmd}"),
            Self::RefreshGuard(cmd) => write!(f, "replace PreToolUse Bash {cmd}"),
            Self::Status => f.write_str("statusLine bash ~/.claude/statusline-command.sh"),
            Self::Allow(rule) => write!(f, "permissions.allow {rule}"),
        }
    }
}
pub(super) fn quote(path: &Path) -> String {
    let mut out = String::new();
    for c in path.to_string_lossy().chars() {
        if !c.is_alphanumeric() && !"/._-+:,@%=".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
fn list(value: &Value) -> Option<&[Value]> {
    if value.is_null() {
        Some(&[])
    } else {
        value.as_array().map(Vec::as_slice)
    }
}
fn bash(matcher: &str) -> bool {
    matches!(matcher, "" | "*")
        || matcher.split(['|', ',', ' ']).any(|s| s == "Bash")
        || Regex::new(matcher).is_ok_and(|re| re.is_match("Bash"))
}
fn changes(settings: &Value, claude: &Path, config: &Path) -> Option<Vec<Change>> {
    let hooks = &settings["hooks"];
    if !settings.is_object() || !(hooks.is_null() || hooks.is_object()) {
        return None;
    }
    let guard = format!("ORCH_CONFIG={} {GUARD}", quote(config));
    let mut session = false;
    let mut current = false;
    let mut refresh = false;
    for event in ["SessionStart", "PreToolUse"] {
        for group in list(&hooks[event])? {
            if !group.is_object() {
                return None;
            }
            let matcher = &group["matcher"];
            let applicable =
                event == "SessionStart" || matcher.is_null() || bash(matcher.as_str()?);
            for hook in list(&group["hooks"])? {
                if !hook.is_object() {
                    return None;
                }
                let Some(cmd) = hook["command"].as_str() else {
                    continue;
                };
                if event == "SessionStart" {
                    session |= cmd == SESSION;
                } else if applicable {
                    current |= cmd == guard;
                    refresh |= cmd == GUARD
                        || (cmd != guard
                            && cmd.starts_with("ORCH_CONFIG=")
                            && cmd
                                .split_whitespace()
                                .rev()
                                .take(2)
                                .eq(["~/.claude/hooks/guard-bash.py", "python3"]));
                }
            }
        }
    }
    let mut edits = vec![];
    if !session {
        edits.push(Change::Session);
    }
    if refresh {
        edits.push(Change::RefreshGuard(guard));
    } else if !current {
        edits.push(Change::Guard(guard));
    }
    if settings["statusLine"]["command"]
        .as_str()
        .is_none_or(str::is_empty)
    {
        edits.push(Change::Status);
    }
    let permissions = &settings["permissions"];
    if (permissions.is_null() || permissions.is_object())
        && let Some(allow) = list(&permissions["allow"])
    {
        let bind = |dir: &str| {
            format!(
                "Bash(python3 {dir}/coordinator/watchers/bind-self.py --output {dir}/coordinator/watchers/bindings/*)"
            )
        };
        for rule in [
            bind("~/.claude"),
            bind(&claude.to_string_lossy()),
            "Bash(heavy-slot stop *)".into(),
        ] {
            if !allow.iter().any(|v| v == &rule) {
                edits.push(Change::Allow(rule));
            }
        }
    }
    Some(edits)
}
pub(super) fn merge(facts: &Facts, out: &mut Vec<Action>) {
    let path = facts.claude().join("settings.json");
    let Ok(value) = serde_json::from_str(facts.content(&path).unwrap_or("{}")) else {
        return;
    };
    if let Some(edits) = changes(&value, &facts.claude(), &facts.settings.path)
        && !edits.is_empty()
    {
        if facts.entries.contains_key(&path) {
            out.push(Action::Backup(path.clone()));
        }
        out.extend(edits.into_iter().map(|e| Action::Merge(path.clone(), e)));
    }
}
