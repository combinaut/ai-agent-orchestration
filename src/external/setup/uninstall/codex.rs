use super::{Error, Record, fs, io, shared};
use serde_json::{Value, json};

impl Record {
    pub(super) fn remove_hooks(&self, kept: &mut Vec<String>) -> Result<(), Error> {
        for hooks in self.profiles.values() {
            hooks.remove(kept)?;
        }
        for (path, created) in &self.codex_guards {
            if !path.exists() && !path.is_symlink() {
                continue;
            }
            if !shared::regular(path) {
                kept.push(format!(
                    "{} because the hooks path changed.",
                    path.display()
                ));
                continue;
            }
            let Some(mut doc) = shared::read_hooks(path, kept)? else {
                continue;
            };
            if !remove_guard(&mut doc) {
                kept.push(format!(
                    "{} because the Codex guard changed or was removed.",
                    path.display()
                ));
                continue;
            }
            if *created && doc == json!({"hooks":{"PreToolUse":[]}}) {
                fs::remove_file(path)?;
                continue;
            }
            self.prune_empty_events(path, &mut doc);
            let text = serde_json::to_string_pretty(&doc).map_err(io::Error::other)?;
            shared::replace(path, &format!("{text}\n"))?;
        }
        Ok(())
    }

    fn prune_empty_events(&self, path: &std::path::Path, doc: &mut Value) {
        let Some(events) = doc["hooks"].as_object_mut() else {
            return;
        };
        if events.get("PreToolUse") == Some(&json!([])) {
            events.remove("PreToolUse");
        }
        if events.get("SessionStart") == Some(&json!([]))
            && self
                .herdr_codex
                .iter()
                .any(|dir| dir.canonicalize().ok().as_deref() == path.parent())
        {
            events.remove("SessionStart");
        }
    }
}

fn remove_guard(doc: &mut Value) -> bool {
    let Some(groups) = doc
        .pointer_mut("/hooks/PreToolUse")
        .and_then(Value::as_array_mut)
    else {
        return false;
    };
    let guard = json!({"type":"command","command":"orch guard --codex"});
    for (index, group) in groups.iter_mut().enumerate() {
        if group["matcher"] != "Bash" {
            continue;
        }
        let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            continue;
        };
        let Some(pos) = list.iter().position(|h| h == &guard) else {
            continue;
        };
        list.remove(pos);
        if list.is_empty() {
            groups.remove(index);
        }
        return true;
    }
    false
}
