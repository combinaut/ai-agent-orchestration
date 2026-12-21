use super::scoped;
use crate::domain::setup::{Action, Entry, Facts, hooks::quote};
use serde_json::json;
use std::collections::BTreeSet;

pub(super) fn agy(facts: &Facts, out: &mut Vec<Action>, files: &mut super::Files) {
    let dir = facts.layout.plugin().join("rules");
    let mut keep = BTreeSet::new();
    for (path, text) in &facts.instructions.rules {
        if scoped(text) {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        let name = name.to_string_lossy();
        let dest = dir.join(format!("claude-{name}"));
        let wanted = format!(
            "---\ntrigger: always_on\n---\n@[{name}]({})",
            path.display()
        );
        if !matches!(facts.entries.get(&dest),Some(Entry::File(s)) if s.trim_end_matches('\n')==wanted)
        {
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
        "ORCH_CONFIG={} python3 -I -S ~/.claude/hooks/guard-bash-agy.py",
        quote(&facts.settings.path)
    );
    let expected =
        include_str!("../agy-hooks.json").replace("\"@COMMAND@\"", &json!(command).to_string());
    if !matches!(facts.entries.get(&path),Some(Entry::File(text)) if text.trim_end_matches('\n') == expected.trim_end_matches('\n'))
    {
        files.insert(path.clone(), expected);
        facts.write_with_backup(path, out);
    }
}
