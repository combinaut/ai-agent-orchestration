use super::{Error, Record, fs, io, shared};
use crate::domain::setup::hooks::codex_command;
use serde_json::{Value, json};

impl Record {
    pub(super) fn remove_hooks(
        &self,
        kept: &mut Vec<String>,
        restoring: bool,
    ) -> Result<(), Error> {
        for (path, hooks) in &self.profiles {
            if self.restores(path, restoring) {
                continue;
            }
            hooks.remove(kept)?;
        }
        self.remove_codex_guards(kept, restoring)
    }

    fn remove_codex_guards(&self, kept: &mut Vec<String>, restoring: bool) -> Result<(), Error> {
        let command = codex_command(&super::super::service_home::executable()?);
        for (path, created) in &self.codex_guards {
            if self.restores(path, restoring) || !path.exists() && !path.is_symlink() {
                continue;
            }
            if !shared::regular(path) {
                let file = path.display();
                kept.push(format!("{file} because the hooks path changed."));
                continue;
            }
            let Some(mut doc) = shared::read_hooks(path, kept)? else {
                continue;
            };
            let removed = remove_guard(&mut doc, &command);
            self.prune_empty_events(path, &mut doc);
            if *created && (removed || restoring) && doc == json!({"hooks":{}}) {
                fs::remove_file(path)?;
                continue;
            }
            if !removed && restoring && doc["hooks"]["PreToolUse"].is_null() {
                continue;
            }
            if !removed {
                kept.push(format!(
                    "{} because the Codex guard changed or was removed.",
                    path.display()
                ));
                continue;
            }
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

fn remove_guard(doc: &mut Value, command: &str) -> bool {
    let Some(groups) = doc
        .pointer_mut("/hooks/PreToolUse")
        .and_then(Value::as_array_mut)
    else {
        return false;
    };
    let current = json!({"type":"command","command":command});
    let guard = json!({"type":"command","command":"orch guard --codex"});
    for (index, group) in groups.iter_mut().enumerate() {
        if group["matcher"] != "Bash" {
            continue;
        }
        let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            continue;
        };
        let Some(pos) = list.iter().position(|h| h == &guard || h == &current) else {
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

#[test]
fn removes_either_codex_launcher_and_keeps_custom_commands() {
    let current = "'/home/test user/bin/orch' guard --codex";
    for cmd in ["orch guard --codex", current] {
        let mine = json!({"type":"command","command":"/other/orch guard --codex"});
        let guard = json!({"type":"command","command":cmd});
        let group = json!({"matcher":"Bash","hooks":[mine,guard]});
        let mut doc = json!({"hooks":{"PreToolUse":[group]}});
        assert!(remove_guard(&mut doc, current));
        assert_eq!(doc["hooks"]["PreToolUse"][0]["hooks"], json!([mine]));
    }
}

#[test]
fn restore_retry_removes_only_kit_created_empty_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("hooks.json");
    let mut record = Record::default();
    let mut kept = vec![];
    for created in [false, true] {
        record.codex_guards.insert(path.clone(), created);
        fs::write(&path, r#"{"hooks":{}}"#).unwrap();
        record.remove_hooks(&mut kept, true).unwrap();
        assert!(kept.is_empty(), "{kept:?}");
        assert_eq!(path.exists(), !created);
    }
}
