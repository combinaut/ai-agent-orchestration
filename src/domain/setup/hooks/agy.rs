use serde_json::{Value, json};
use std::path::Path;

const KEY: &str = "ai-agent-orchestration-guard-bash";

fn script(cmd: &str) -> Option<String> {
    if let Some(path) = super::legacy::script(cmd) {
        return Some(path);
    }
    let args = shlex::split(cmd)?;
    match args.as_slice() {
        [config, exe, i, s, path]
            if config.starts_with("ORCH_CONFIG=")
                && exe == "python3"
                && i == "-I"
                && s == "-S"
                && path == "~/.claude/hooks/guard-bash-agy.py" =>
        {
            Some(path.clone())
        }
        _ => None,
    }
}

pub(super) fn scripts(doc: &Value) -> impl Iterator<Item = String> + '_ {
    doc[KEY]["PreToolUse"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| g["hooks"].as_array())
        .flatten()
        .filter_map(|h| script(h["command"].as_str()?))
}

fn managed(cmd: &str, launcher: &Path) -> bool {
    if script(cmd).is_some() {
        return true;
    }
    let Some(args) = shlex::split(cmd) else {
        return false;
    };
    matches!(args.as_slice(), [config,exe,guard,agy]
        if config.starts_with("ORCH_CONFIG=")
            && (exe == "orch" || Path::new(exe) == launcher)
            && guard == "guard" && agy == "--agy")
}

pub(crate) fn prune_agy(doc: &mut Value, launcher: &Path) {
    let Some(groups) = doc
        .get_mut(KEY)
        .and_then(|group| group.get_mut("PreToolUse"))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    groups.retain_mut(|group| {
        let Some(hooks) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let empty = hooks.is_empty();
        hooks.retain(|h| {
            !h["command"]
                .as_str()
                .is_some_and(|cmd| managed(cmd, launcher))
        });
        empty || !hooks.is_empty()
    });
    if groups.is_empty()
        && doc[KEY].as_object().is_some_and(|obj| obj.len() == 1)
        && let Some(obj) = doc.as_object_mut()
    {
        obj.remove(KEY);
    }
}

pub(in crate::domain::setup) fn merge(
    text: Option<&str>,
    command: &str,
    launcher: &Path,
) -> Option<String> {
    let mut doc: Value = serde_json::from_str(text?).ok()?;
    prune_agy(&mut doc, launcher);
    if doc == json!({}) || !doc.is_object() {
        return None;
    }
    let guard = json!({"matcher":"run_command|manage_task","hooks":[{"type":"command","command":command,"timeout":10}]});
    if let Some(groups) = doc
        .get_mut(KEY)
        .and_then(|group| group.get_mut("PreToolUse"))
        .and_then(Value::as_array_mut)
    {
        groups.push(guard);
    } else {
        doc[KEY] = json!({"PreToolUse":[guard]});
    }
    Some(format!("{}\n", serde_json::to_string_pretty(&doc).ok()?))
}
