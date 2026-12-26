use super::{Hooks, Value, array, commands};

impl Hooks {
    pub(super) fn owns_status(&self, doc: &Value) -> bool {
        let Some(recorded) = &self.status else {
            return false;
        };
        let current = &doc["statusLine"];
        if recorded == current {
            return true;
        }
        recorded["command"].is_string() && recorded["command"] == current["command"]
    }

    pub(super) fn report_changes(&self, doc: &Value, kept: &mut Vec<String>) {
        let path = self.path.display();
        for cmd in &self.commands {
            if !commands(doc).any(|v| v == cmd) {
                kept.push(format!(
                    "hook settings in {path} because {} changed or was removed.",
                    cmd["command"]
                ));
            }
        }
        for rule in &self.allow {
            if !array(&doc["permissions"]["allow"]).any(|v| v == rule) {
                kept.push(format!(
                    "permissions in {path} because {rule} changed or was removed."
                ));
            }
        }
        if self.status.is_some() && !self.owns_status(doc) {
            kept.push(format!(
                "status line in {path} because it changed or was removed."
            ));
        }
    }
}

impl super::Record {
    pub(in crate::external::setup::uninstall) fn recover_hooks(
        &mut self,
    ) -> Result<(), super::Error> {
        if let Some(hooks) = self.hooks.take() {
            self.profiles.insert(hooks.path.clone(), hooks);
        }
        if let Some((hash, prior)) = self.prior_hooks.take()
            && super::regular(&prior.path)
            && super::super::digest(&prior.path)? == hash
        {
            self.profiles.insert(prior.path.clone(), prior);
        }
        Ok(())
    }
}

pub(super) fn generated_only(doc: &Value) -> bool {
    let mut rest = doc.clone();
    for key in crate::domain::setup::hooks::EVENTS.map(|(event, _)| event) {
        if rest["hooks"][key] == serde_json::json!([])
            && let Some(hooks) = rest["hooks"].as_object_mut()
        {
            hooks.remove(key);
        }
    }
    if rest["permissions"]["allow"] == serde_json::json!([])
        && let Some(obj) = rest["permissions"].as_object_mut()
    {
        obj.remove("allow");
    }
    for key in ["hooks", "permissions"] {
        if rest[key] == serde_json::json!({})
            && let Some(obj) = rest.as_object_mut()
        {
            obj.remove(key);
        }
    }
    rest == serde_json::json!({})
}

pub(super) fn prune_list(parent: &mut Value, key: &str, prune: impl FnOnce(&mut Vec<Value>)) {
    let Some(map) = parent.as_object_mut() else {
        return;
    };
    let Some(list) = map.get_mut(key).and_then(Value::as_array_mut) else {
        return;
    };
    if !list.is_empty() {
        prune(list);
        if list.is_empty() {
            map.remove(key);
        }
    }
}

impl Hooks {
    pub(super) fn original_text(&self, doc: &Value) -> Option<String> {
        let (path, hash) = self.original.as_ref()?;
        if !super::regular(path) || super::super::digest(path).ok().as_ref() != Some(hash) {
            return None;
        }
        let text = std::fs::read_to_string(path).ok()?;
        let original: Value = serde_json::from_str(&text).ok()?;
        (original == *doc).then_some(text)
    }
}

pub(in crate::external::setup::uninstall) fn read_hooks(
    path: &std::path::Path,
    kept: &mut Vec<String>,
) -> Result<Option<Value>, super::Error> {
    match serde_json::from_slice(&std::fs::read(path)?) {
        Ok(doc) => Ok(Some(doc)),
        Err(error) => {
            kept.push(format!(
                "{} because its JSON is invalid ({error}).",
                path.display()
            ));
            Ok(None)
        }
    }
}

impl Hooks {
    pub(super) fn new(
        file: std::path::PathBuf,
        backup: Option<&std::path::PathBuf>,
        before: &Value,
    ) -> Self {
        Self {
            path: file,
            commands: vec![],
            allow: vec![],
            status: None,
            created: backup.is_none(),
            original: backup.and_then(|p| {
                let path = p.canonicalize().ok()?;
                Some((path, super::super::digest(p).ok()?))
            }),
            added_keys: ["hooks", "permissions"]
                .into_iter()
                .filter(|key| before.get(*key).is_none())
                .map(str::to_owned)
                .collect(),
        }
    }
}
