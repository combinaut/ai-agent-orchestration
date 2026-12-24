use super::{Facts, Path, Value, changes};

pub(super) fn settings(facts: &Facts, path: &Path) -> Result<Value, String> {
    if !facts.entries.contains_key(path) {
        return Ok(serde_json::json!({}));
    }
    let text = facts
        .content(path)
        .ok_or_else(|| format!("{}: expected a readable settings file", path.display()))?;
    let doc: Value =
        serde_json::from_str(text).map_err(|err| format!("{}: {err}", path.display()))?;
    if !doc.is_object() || doc.get("hooks").is_some_and(|v| !v.is_object()) {
        return Err(format!(
            "{}: settings and hooks must be JSON objects",
            path.display()
        ));
    }
    Ok(doc)
}

pub(in crate::domain::setup) fn refusal(facts: &Facts) -> Option<String> {
    if facts.links_only {
        return None;
    }
    let path = facts.layout.claude_settings();
    match settings(facts, &path) {
        Err(reason) => Some(reason),
        Ok(doc) if changes(&doc, facts).is_none() => Some(format!(
            "{}: invalid SessionStart or PreToolUse hook groups",
            path.display()
        )),
        Ok(_) => super::codex::guard(facts).err(),
    }
}

pub(super) fn has_guard(cmd: &str, guard: &str) -> bool {
    if !cmd.starts_with("ORCH_CONFIG=") || cmd == guard {
        return cmd == guard;
    }
    let Some(words) = shlex::split(cmd) else {
        return false;
    };
    let [env @ .., exe, arg] = words.as_slice() else {
        return false;
    };
    exe == "orch" && arg == "guard" && env.iter().all(|s| s.contains('='))
}
