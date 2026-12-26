use super::{Error, Path, PathBuf, Record, fs, io};
use crate::domain::setup::{END, Facts, START};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Hooks {
    path: PathBuf,
    commands: Vec<Value>,
    allow: Vec<Value>,
    status: Option<Value>,
    created: bool,
    #[serde(default)]
    original: Option<(PathBuf, String)>,
    #[serde(default)]
    added_keys: Vec<String>,
}

fn array(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}
fn commands(doc: &Value) -> impl Iterator<Item = &Value> {
    crate::domain::setup::hooks::EVENTS
        .map(|(event, _)| event)
        .into_iter()
        .flat_map(|k| array(&doc["hooks"][k]))
        .flat_map(|g| array(&g["hooks"]))
}
fn additions<'a>(
    before: impl Iterator<Item = &'a Value>,
    after: impl Iterator<Item = &'a Value>,
) -> Vec<Value> {
    let prior: Vec<_> = before.collect();
    after.filter(|v| !prior.contains(v)).cloned().collect()
}

impl Record {
    pub(super) fn hooks(
        &mut self,
        f: &Facts,
        file: PathBuf,
        bytes: &[u8],
        backup: Option<&PathBuf>,
    ) -> Result<(), Error> {
        let p = f.layout.claude_settings();
        let before: Value =
            serde_json::from_str(f.content(&p).filter(|s| !s.is_empty()).unwrap_or("{}"))
                .map_err(io::Error::other)?;
        let after: Value = serde_json::from_slice(bytes).map_err(io::Error::other)?;
        if backup.is_some()
            && let Some(prior) = self.profiles.get(&file)
        {
            self.prior_hooks = Some((super::digest(&file)?, prior.clone()));
        }
        let entry = self.profiles.entry(file.clone()).or_insert_with(|| Hooks {
            path: file,
            commands: vec![],
            allow: vec![],
            status: None,
            created: backup.is_none(),
            original: backup.and_then(|p| {
                let path = p.canonicalize().ok()?;
                Some((path, super::digest(p).ok()?))
            }),
            added_keys: ["hooks", "permissions"]
                .into_iter()
                .filter(|key| before.get(*key).is_none())
                .map(str::to_owned)
                .collect(),
        });
        entry
            .commands
            .retain(|cmd| commands(&after).any(|v| v == cmd));
        entry
            .commands
            .extend(additions(commands(&before), commands(&after)));
        entry.allow.extend(additions(
            array(&before["permissions"]["allow"]),
            array(&after["permissions"]["allow"]),
        ));
        if before["statusLine"] != after["statusLine"] {
            entry.status = Some(after["statusLine"].clone());
        }
        entry.allow.dedup();
        Ok(())
    }
    pub(super) fn sections(&mut self, p: PathBuf, text: &str) {
        let mut blocks = vec![];
        let mut start = None;
        for line in text.split_inclusive('\n') {
            let value = line.trim_end();
            if value == START
                || start.is_none() && value.starts_with("<!-- orchestration:start")
                || value.starts_with("# >>> ai-agent-orchestration ")
                || value.starts_with("# >>> combinaut.agents ")
            {
                start = text.substr_range(line).map(|range| range.start);
            }
            if (value == END
                || value == "<!-- orchestration:end -->" && !text.contains(START)
                || value.starts_with("# <<< "))
                && let Some(i) = start.take()
                && let Some(end) = text.substr_range(line)
            {
                blocks.push(text[i..end.end].to_owned());
            }
        }
        blocks.retain(|b| {
            !self.prior_keys.contains(b) || self.blocks.get(&p).is_some_and(|old| old.contains(b))
        });
        if !blocks.is_empty() {
            self.blocks.insert(p, blocks);
        }
    }
}

impl Hooks {
    pub(super) fn remove(&self, kept: &mut Vec<String>) -> Result<(), Error> {
        if !regular(&self.path) {
            if self.path.exists() || self.path.is_symlink() {
                kept.push(format!(
                    "{} because the settings path changed.",
                    self.path.display()
                ));
            }
            return Ok(());
        }
        let Some(mut doc) = read_hooks(&self.path, kept)? else {
            return Ok(());
        };
        self.report_changes(&doc, kept);
        let before = doc.clone();
        self.prune(&mut doc);
        if before == doc {
            return Ok(());
        }
        if self.created && changes::generated_only(&doc) {
            fs::remove_file(&self.path)?;
            return Ok(());
        }
        if let Some(text) = self.original_text(&doc) {
            return replace(&self.path, &text);
        }
        replace(
            &self.path,
            &format!(
                "{}\n",
                serde_json::to_string_pretty(&doc).map_err(io::Error::other)?
            ),
        )
    }
    fn prune(&self, doc: &mut Value) {
        for key in crate::domain::setup::hooks::EVENTS.map(|(event, _)| event) {
            changes::prune_list(&mut doc["hooks"], key, |groups| {
                groups.retain_mut(|g| self.keep(g));
            });
        }
        changes::prune_list(&mut doc["permissions"], "allow", |entries| {
            entries.retain(|v| !self.allow.contains(v));
        });
        for key in &self.added_keys {
            if doc[key] == serde_json::json!({})
                && let Some(obj) = doc.as_object_mut()
            {
                obj.remove(key);
            }
        }
        if self.owns_status(doc)
            && let Some(obj) = doc.as_object_mut()
        {
            obj.remove("statusLine");
        }
    }
    fn keep(&self, g: &mut Value) -> bool {
        let Some(list) = g.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let len = list.len();
        list.retain(|v| !self.commands.contains(v));
        len == 0 || !list.is_empty()
    }
}

pub(super) fn regular(p: &Path) -> bool {
    p.is_file() && !p.is_symlink() && p.canonicalize().is_ok_and(|q| q == p)
}
pub(super) fn replace(path: &Path, text: &str) -> Result<(), Error> {
    use std::io::Write;
    let mut tmp = tempfile::NamedTempFile::new_in(super::apply::parent(path)?)?;
    tmp.write_all(text.as_bytes())?;
    tmp.as_file()
        .set_permissions(path.metadata()?.permissions())?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

mod changes;
mod legacy;

pub(super) use changes::read_hooks;
