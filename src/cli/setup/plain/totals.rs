use super::{Action, Facts, Write, io};
use std::path::Path;

fn generated(facts: &Facts, path: &Path) -> bool {
    let plugin = facts.layout.plugin();
    path == facts.layout.codex.join("AGENTS.md")
        || path == plugin.join("hooks.json")
        || path.starts_with(plugin.join("rules"))
        || facts.units.templates.contains_key(path)
        || path.ends_with("chrome-pr-tabs/pr-tabs-host")
        || path.ends_with("NativeMessagingHosts/orch.pr_tabs.json")
}

pub(super) fn linked(facts: &Facts, action: &Action) -> bool {
    match action {
        Action::Link(..) | Action::Register(_) => true,
        Action::Write(path) => generated(facts, path),
        _ => false,
    }
}

pub(super) fn unchanged(facts: &Facts, out: &mut impl Write) -> io::Result<usize> {
    let mut count = 0;
    let actions = crate::domain::setup::plan(facts);
    for (p, entry) in &facts.entries {
        if !matches!(entry, super::Entry::File(_))
            || !generated(facts, p)
            || facts.instructions.unsafe_rules.contains(p)
        {
            continue;
        }
        if actions
            .iter()
            .any(|a| matches!(a,Action::Write(path)|Action::Remove(path) if path==p))
        {
            continue;
        }
        writeln!(out, "{:<15} {}", "already set", p.display())?;
        count += 1;
    }
    Ok(count)
}
