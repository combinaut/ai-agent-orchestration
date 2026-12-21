use super::{Action, Facts, Write, io};
use std::path::Path;

fn generated(facts: &Facts, path: &Path) -> bool {
    let plugin = facts.layout.plugin();
    path == facts.layout.codex.join("AGENTS.md")
        || path == plugin.join("hooks.json")
        || path.starts_with(plugin.join("rules"))
        || facts.units.templates.contains_key(path)
        || path.ends_with("state/pr-tabs/pr-tabs-host")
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::setup::{Entry, plan, pr_tabs::Registration};
    fn assert_no_profile(facts: &Facts) {
        let mut output = vec![];
        super::super::notes(facts, &mut output).unwrap();
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("no Chrome profile")
        );
    }
    #[test]
    fn chrome_summary_counts_both_files_and_repairs_mode() {
        let mut facts = Facts::default();
        facts.layout.home = "/home/me".into();
        facts.layout.orch = "/home/me/.orch".into();
        facts.layout.repo = "/kit".into();
        facts.settings.path = "/config".into();
        let profile = Path::new("/chrome");
        let launcher = facts.layout.orch.join("state/pr-tabs/pr-tabs-host");
        let host = Registration::plan(profile, launcher.clone(), Path::new("/orch"), "/bin", None)
            .unwrap();
        let files = [host.launcher.clone(), host.manifest.clone()];
        let count = |f: &Facts| {
            plan(f)
                .iter()
                .filter(|a| matches!(a,Action::Write(p) if files.contains(p)) && linked(f, a))
                .count()
        };
        assert_eq!(count(&facts), 0);
        assert_no_profile(&facts);
        facts.integration.chrome = Some(profile.into());
        facts.integration.host = Some(host);
        assert_eq!(count(&facts), 2);
        let host = facts.integration.host.as_ref().unwrap();
        facts
            .entries
            .insert(launcher, Entry::File(host.script.clone()));
        facts.entries.insert(
            host.manifest.clone(),
            Entry::File(serde_json::to_string(&host.contents).unwrap()),
        );
        assert_eq!(count(&facts), 0);
        assert_eq!(unchanged(&facts, &mut vec![]).unwrap(), 2);
        facts.integration.host_needs_mode = true;
        assert_eq!(count(&facts), 1);
    }
}
