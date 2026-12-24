use super::scoped;
use crate::domain::setup::{Action, Entry, Facts, hooks::quote};
use serde_json::json;
use std::{collections::BTreeSet, path::PathBuf};

impl Facts {
    fn agy_rules(&self) -> impl Iterator<Item = (PathBuf, String)> {
        let dir = self.layout.plugin().join("rules");
        self.instructions
            .rules
            .iter()
            .filter_map(move |(path, text)| {
                if scoped(text) {
                    return None;
                }
                let name = path.file_name()?.to_string_lossy();
                let dest = dir.join(format!("claude-{name}"));
                let wanted = format!(
                    "---\ntrigger: always_on\n---\n@[{name}]({})",
                    path.display()
                );
                Some((dest, wanted))
            })
    }

    fn matches_rule(&self, dest: &std::path::Path, wanted: &str) -> bool {
        matches!(self.entries.get(dest), Some(Entry::File(s)) if s.trim_end_matches('\n') == wanted)
    }

    pub(crate) fn installed_agy_rules(&self) -> impl Iterator<Item = PathBuf> {
        self.agy_rules()
            .filter_map(|(dest, wanted)| self.matches_rule(&dest, &wanted).then_some(dest))
    }
}

pub(super) fn agy(facts: &Facts, out: &mut Vec<Action>, files: &mut super::Files) {
    let dir = facts.layout.plugin().join("rules");
    let mut keep = BTreeSet::new();
    for (dest, wanted) in facts.agy_rules() {
        if !facts.matches_rule(&dest, &wanted) {
            files.insert(dest.clone(), format!("{wanted}\n"));
            facts.write_with_backup(dest.clone(), out);
        }
        keep.insert(dest);
    }
    let stale = facts.entries.iter().filter(|(path, entry)| {
        path.parent() == Some(&dir)
            && matches!(entry, Entry::File(_))
            && path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("claude-"))
            && !keep.contains(*path)
    });
    out.extend(stale.map(|(p, _)| Action::Remove(p.clone())));
}

pub(super) fn agy_hooks(facts: &Facts, out: &mut Vec<Action>, files: &mut super::Files) {
    let path = facts.layout.plugin().join("hooks.json");
    let command = format!(
        "ORCH_CONFIG={} orch guard --agy",
        quote(&facts.settings.path)
    );
    let expected =
        include_str!("../agy-hooks.json").replace("\"@COMMAND@\"", &json!(command).to_string());
    let expected =
        super::super::hooks::agy::merge(facts.content(&path), &command).unwrap_or(expected);
    if !matches!(facts.entries.get(&path),Some(Entry::File(text)) if text.trim_end_matches('\n') == expected.trim_end_matches('\n'))
    {
        files.insert(path.clone(), expected);
        facts.write_with_backup(path, out);
    }
}
