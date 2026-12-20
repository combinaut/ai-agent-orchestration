use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use super::{Action, Destination, Entry, Facts, Inventory, Layout};

fn skill_links(layout: &Layout, skill: &str) -> [(PathBuf, PathBuf); 3] {
    let suffix = Path::new("skills").join(skill);
    [
        layout.claude(),
        layout.home.join(".agents"),
        layout.plugin(),
    ]
    .map(|root| (root.join(&suffix), layout.repo.join(&suffix)))
}

pub(crate) fn targets(layout: &Layout, inventory: &Inventory) -> BTreeMap<PathBuf, PathBuf> {
    let mut links: BTreeMap<_, _> = inventory
        .skills
        .iter()
        .flat_map(|skill| skill_links(layout, skill))
        .collect();
    for (kind, path) in &inventory.sources {
        let dest = match kind {
            Destination::Claude => layout.claude().join(path),
            Destination::Bin => layout.home.join(".local/bin").join(path),
            Destination::Agy(name) => layout.plugin().join(name),
        };
        links.insert(dest, layout.repo.join(path));
    }
    links.insert(
        layout.plugin().join("rules/AGENTS.md"),
        layout.claude().join("CLAUDE.md"),
    );
    links
}

fn shared_owned(facts: &Facts, path: &Path, entry: &Entry) -> bool {
    let real = match entry {
        Entry::Link {
            resolved: Some(p), ..
        } => p.as_path(),
        Entry::Directory => path,
        _ => return false,
    };
    let Some(name) = path.file_name() else {
        return false;
    };
    let claude = facts.layout.claude().join("skills").join(name);
    real.starts_with(&facts.layout.repo)
        || matches!(facts.entries.get(&claude), Some(Entry::Link { resolved: Some(p), .. }) if p == real)
}

fn replace_parent(facts: &Facts, path: &Path) -> bool {
    let claude = facts.layout.claude();
    if path == claude || !path.starts_with(&claude) {
        return false;
    }
    let Some(Entry::Link { resolved, .. }) = facts.entries.get(path) else {
        return false;
    };
    path.starts_with(claude.join("coordinator"))
        || resolved
            .as_ref()
            .is_some_and(|p| p.starts_with(&facts.layout.repo))
}

fn parent_replaced(path: &Path, replaced: &BTreeSet<PathBuf>) -> bool {
    path.ancestors().skip(1).any(|a| replaced.contains(a))
}

fn directories(
    facts: &Facts,
    links: &BTreeMap<PathBuf, PathBuf>,
    out: &mut Vec<Action>,
) -> BTreeSet<PathBuf> {
    let runtime = facts.layout.runtime_dirs();
    let replaced: BTreeSet<_> = links
        .keys()
        .flat_map(|p| p.ancestors().skip(1))
        .chain(runtime.iter().flat_map(|p| p.ancestors()))
        .filter(|p| replace_parent(facts, p))
        .map(Path::to_owned)
        .collect();
    let roots = replaced.iter().filter(|p| !parent_replaced(p, &replaced));
    out.extend(roots.flat_map(|p| [Action::Backup(p.clone()), Action::Directory(p.clone())]));
    let missing = runtime
        .into_iter()
        .filter(|p| !replaced.contains(p))
        .filter(|p| !facts.entries.contains_key(p) || parent_replaced(p, &replaced));
    out.extend(missing.map(Action::Directory));
    replaced
}

fn stale(facts: &Facts, path: &Path) -> bool {
    let Some(Entry::Link {
        target, resolved, ..
    }) = facts.entries.get(path)
    else {
        return false;
    };
    let excluded = path
        .strip_prefix(facts.layout.claude().join("coordinator"))
        .is_ok_and(|s| facts.layout.repo.join("coordinator").join(s) == *target);
    let deleted = facts.checkout == super::Checkout::Behind
        && facts.inventory.removed(&facts.layout.repo, target);
    target.starts_with(&facts.layout.repo) && (resolved.is_none() || excluded || deleted)
}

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

fn backup_skills(facts: &Facts, out: &mut Vec<Action>) {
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

enum LinkState {
    Foreign,
    Current,
    Conflict,
    Missing,
}

fn classify(facts: &Facts, path: &Path, target: &Path, replaced: &BTreeSet<PathBuf>) -> LinkState {
    if path.starts_with(facts.layout.home.join(".agents/skills")) && facts.shared_skills_alias {
        return LinkState::Foreign;
    }
    let Some(entry) = facts.entries.get(path) else {
        return LinkState::Missing;
    };
    if path.ancestors().any(|p| replaced.contains(p)) {
        return LinkState::Missing;
    }
    if path.starts_with(facts.layout.home.join(".agents/skills"))
        && !shared_owned(facts, path, entry)
    {
        return LinkState::Foreign;
    }
    if matches!(entry,Entry::Link{target:t,..} if t==target) {
        return LinkState::Current;
    }
    LinkState::Conflict
}

pub(super) fn sync(facts: &Facts, out: &mut Vec<Action>) {
    let links = targets(&facts.layout, &facts.inventory);
    let replaced = directories(facts, &links, out);
    out.extend(
        facts
            .manifest
            .iter()
            .flatten()
            .filter(|p| !links.contains_key(*p) && stale(facts, p))
            .cloned()
            .map(Action::Remove),
    );
    let mut managed = BTreeSet::new();
    for (path, target) in links {
        match classify(facts, &path, &target, &replaced) {
            LinkState::Foreign => continue,
            LinkState::Current => {
                managed.insert(path);
                continue;
            }
            LinkState::Conflict => out.push(Action::Backup(path.clone())),
            LinkState::Missing => (),
        }
        managed.insert(path.clone());
        out.push(Action::Link(path, target));
    }
    backup_skills(facts, out);
    if facts.manifest.as_ref() != Some(&managed) {
        out.push(Action::Write(facts.layout.claude().join(".orch-links")));
    }
}
