use crate::domain::setup::{Action, Entry, Facts};
use std::path::Path;

fn skill_backup(path: &Path) -> bool {
    let name = path.to_string_lossy();
    let Some((_, suffix)) = name.rsplit_once(".bak.") else {
        return false;
    };
    let mut parts = suffix.split('.');
    parts
        .next()
        .is_some_and(|v| v.len() == 14 && v.bytes().all(|b| b.is_ascii_digit()))
        && parts.next().is_none_or(|n| n.parse::<u32>().is_ok())
        && parts.next().is_none()
}

pub(super) fn backup_skills(facts: &Facts, out: &mut Vec<Action>) {
    let commands = facts.layout.claude().join("commands");
    let skills = facts.layout.claude().join("skills");
    out.extend(
        facts
            .inventory
            .skills
            .iter()
            .map(|skill| commands.join(format!("{skill}.md")))
            .filter(|p| facts.entries.contains_key(p))
            .map(Action::Backup),
    );
    if matches!(facts.entries.get(&skills), Some(Entry::Link { .. })) {
        return;
    }
    out.extend(
        facts
            .entries
            .keys()
            .filter(|p| p.parent() == Some(&skills) && skill_backup(p))
            .cloned()
            .map(Action::Backup),
    );
}
