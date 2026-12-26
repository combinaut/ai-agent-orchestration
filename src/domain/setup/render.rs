use super::{
    Action, Error, Facts,
    hooks::{Change, SESSION, bash, outdated},
    links, rules,
};
use crate::domain::statusline::{COMMAND, REFRESH_SECONDS};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write, path::PathBuf};

fn array(value: &mut Value) -> Result<&mut Vec<Value>, Error> {
    if value.is_null() {
        *value = json!([]);
    }
    value
        .as_array_mut()
        .ok_or_else(|| Error::Refused("invalid hook list".into()))
}

fn defaults(hook: &mut Value) {
    if let Some(fields) = hook.as_object_mut() {
        fields.entry("onFailure").or_insert(json!("block"));
        fields.entry("timeout").or_insert(json!(60));
    }
}

fn refresh(group: &mut Value, guard: &str, block: bool) {
    let managed = block && group["matcher"] == "Bash";
    if !bash(group["matcher"].as_str().unwrap_or("")) {
        return;
    }
    for hook in group["hooks"].as_array_mut().into_iter().flatten() {
        if hook["command"]
            .as_str()
            .is_some_and(|cmd| outdated(cmd, guard))
        {
            hook["command"] = json!(guard);
        }
        if managed && hook["command"] == guard {
            defaults(hook);
        }
    }
}

fn session(groups: &mut Vec<Value>) {
    let hooks = groups
        .iter_mut()
        .filter_map(|g| g["hooks"].as_array_mut())
        .flatten();
    for hook in hooks {
        if matches!(
            hook["command"].as_str(),
            Some("bash ~/.claude/hooks/orch-update-check.sh" | "orch update hook")
        ) {
            hook["command"] = json!(SESSION);
            return;
        }
    }
    groups.push(json!({"hooks":[{"type":"command","command":SESSION}]}));
}

fn edit(doc: &mut Value, change: &Change, block: bool) -> Result<(), Error> {
    match change {
        Change::Session => session(array(&mut doc["hooks"]["SessionStart"])?),
        Change::ClaudeEvent(event, matcher) => {
            claude_hook(doc, event, matcher)?;
        }
        Change::Guard(cmd) => {
            let mut hook = json!({"type":"command","command":cmd});
            if block {
                defaults(&mut hook);
            }
            array(&mut doc["hooks"]["PreToolUse"])?.push(json!({"matcher":"Bash","hooks":[hook]}));
        }
        Change::RefreshGuard(cmd) => {
            let groups = array(&mut doc["hooks"]["PreToolUse"])?;
            super::hooks::legacy::prune(groups, Some(cmd));
            for group in groups {
                refresh(group, cmd, block);
            }
        }
        Change::Status => {
            let status = &mut doc["statusLine"];
            if !status.is_object() {
                *status = json!({});
            }
            status["type"] = json!("command");
            status["command"] = json!(COMMAND);
            if status.get("refreshInterval").is_none() {
                status["refreshInterval"] = json!(REFRESH_SECONDS);
            }
        }
        Change::RefreshStatus => doc["statusLine"]["refreshInterval"] = json!(REFRESH_SECONDS),
        Change::Allow(rule) => array(&mut doc["permissions"]["allow"])?.push(json!(rule)),
    }
    Ok(())
}

pub(crate) fn documents(
    facts: &Facts,
    actions: &[Action],
) -> Result<BTreeMap<PathBuf, String>, Error> {
    let mut files = rules::sync(facts, &mut vec![]);
    if let Some(body) = super::hooks::codex::guard(facts).map_err(Error::Refused)? {
        files.insert(facts.layout.codex.join("hooks.json"), body);
    }
    let mut manifest = String::new();
    for path in links::managed(facts) {
        let _ = writeln!(manifest, "{}", path.display());
    }
    files.insert(facts.layout.manifest(), manifest);
    let path = facts.layout.claude_settings();
    if !actions.iter().any(|a| matches!(a, Action::Merge(..))) {
        return Ok(files);
    }
    let mut doc = super::hooks::settings(facts, &path).map_err(Error::Refused)?;
    for action in actions {
        if let Action::Merge(_, edit_hook) = action {
            edit(
                &mut doc,
                edit_hook,
                super::hook_failure::supports_block(facts),
            )?;
        }
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| Error::Probe(e.to_string()))?;
    files.insert(path, format!("{text}\n"));
    Ok(files)
}

fn claude_hook(doc: &mut Value, event: &str, matcher: &str) -> Result<(), Error> {
    let groups = array(&mut doc["hooks"][event])?;
    for group in groups
        .iter_mut()
        .filter(|g| g["matcher"].as_str().unwrap_or_default() == matcher)
    {
        for hook in group["hooks"].as_array_mut().into_iter().flatten() {
            if hook["command"] == "orch claude-event" {
                hook["command"] = json!(super::hooks::EVENT_COMMAND);
                return Ok(());
            }
        }
    }
    let hook = json!({"type":"command","command":super::hooks::EVENT_COMMAND,"timeout":5});
    groups.push(json!({"matcher":matcher,"hooks":[hook]}));
    Ok(())
}
