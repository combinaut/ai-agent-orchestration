use super::{Facts, Path, Value, changes};

pub(in crate::domain::setup) fn settings(facts: &Facts, path: &Path) -> Result<Value, String> {
    if !facts.entries.contains_key(path) {
        return Ok(serde_json::json!({}));
    }
    let text = facts
        .content(path)
        .ok_or_else(|| format!("{}: expected a readable settings file", path.display()))?;
    if text.is_empty() && path == facts.layout.claude_settings() {
        return Ok(serde_json::json!({}));
    }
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
    claude_refusal(facts).or_else(|| super::codex::guard(facts).err())
}

pub(in crate::domain::setup) fn claude_refusal(facts: &Facts) -> Option<String> {
    if facts.links_only {
        return None;
    }
    let path = facts.layout.claude_settings();
    match settings(facts, &path) {
        Err(reason) => Some(reason),
        Ok(doc) if changes(&doc, facts).is_none() => {
            let event = invalid_event(&doc["hooks"]).unwrap_or("Claude");
            Some(format!("{}: invalid {event} hook groups", path.display()))
        }
        Ok(_) => None,
    }
}

fn invalid_event(hooks: &Value) -> Option<&'static str> {
    for event in [super::Event::Session, super::Event::Bash] {
        if super::event_commands(hooks, event).is_none() {
            return Some(event.key());
        }
    }
    super::EVENTS
        .into_iter()
        .map(|(event, _)| event)
        .find(|event| super::list(&hooks[*event]).is_none())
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
impl crate::domain::setup::Layout {
    pub(crate) fn hook_file(&self, path: &Path) -> bool {
        path == self.claude_settings() || path == self.codex.join("hooks.json")
    }
}
