use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use super::{Action, Destination, Entry, Facts, Inventory, Layout};

mod directories;
mod skill_backups;
use directories::directories;
use skill_backups::backup_skills;

fn skill_links(layout: &Layout, skill: &str) -> [(PathBuf, PathBuf); 3] {
    let suffix = Path::new("skills").join(skill);
    [
        layout.claude(),
        layout.home.join(".agents"),
        layout.plugin(),
    ]
    .map(|root| (root.join(&suffix), layout.repo.join(&suffix)))
}

pub(crate) fn ordered<'a>(
    layout: &'a Layout,
    inventory: &'a Inventory,
) -> impl Iterator<Item = (PathBuf, PathBuf)> + 'a {
    let shared = inventory
        .skills
        .iter()
        .flat_map(|s| skill_links(layout, s).into_iter().take(2));
    let files = inventory.sources.iter().map(|(kind, path)| {
        let dest = match kind {
            Destination::Claude => layout.claude().join(path),
            Destination::Bin => layout.home.join(".local/bin").join(path),
            Destination::Agy(name) => layout.plugin().join(name),
        };
        let target = if matches!(kind, Destination::Bin) {
            layout.executable.clone()
        } else {
            layout.repo.join(path)
        };
        (dest, target)
    });
    let agy = inventory.skills.iter().map(|s| {
        let [_, _, link] = skill_links(layout, s);
        link
    });
    let rules = (
        layout.plugin().join("rules/AGENTS.md"),
        layout.claude().join("CLAUDE.md"),
    );
    shared.chain(files).chain(agy).chain([rules])
}

pub(crate) fn targets(layout: &Layout, inventory: &Inventory) -> BTreeMap<PathBuf, PathBuf> {
    ordered(layout, inventory).collect()
}

pub(crate) fn managed(facts: &Facts) -> Vec<PathBuf> {
    let mut entries = sync(facts, &mut vec![]);
    ordered(&facts.layout, &facts.inventory)
        .filter_map(|(p, _)| entries.take(&p))
        .collect()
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

impl Facts {
    pub(crate) fn legacy_checkout(&self) -> PathBuf {
        let claude = self.layout.claude();
        let guard = "hooks/guard-bash.py";
        if let Some(Entry::Link {
            resolved: Some(path),
            ..
        }) = self.entries.get(&claude.join(guard))
            && path.ends_with(guard)
            && let Some(root) = path.ancestors().nth(2)
        {
            return root.to_owned();
        }
        match self.entries.get(&claude) {
            Some(Entry::Link {
                resolved: Some(dir),
                ..
            }) => dir,
            _ => &claude,
        }
        .join("ai-agent-orchestration")
    }

    pub(crate) fn skill_collision(&self, path: &Path) -> bool {
        !self.shared_skills_alias
            && path.starts_with(self.layout.home.join(".agents/skills"))
            && self
                .entries
                .get(path)
                .is_some_and(|e| !shared_owned(self, path, e))
    }
}

fn stale(facts: &Facts, path: &Path) -> bool {
    let Some(Entry::Link {
        target, resolved, ..
    }) = facts.entries.get(path)
    else {
        return false;
    };
    let retired = Path::new("skills/todo-panel");
    let old = facts.layout.claude().join("ai-agent-orchestration");
    if (*target == old.join(retired) || facts.legacy_checkout().join(retired) == *target)
        && skill_links(&facts.layout, "todo-panel")
            .iter()
            .any(|(p, _)| p == path)
    {
        return true;
    }
    let excluded = path
        .strip_prefix(facts.layout.claude().join("coordinator"))
        .is_ok_and(|s| facts.layout.repo.join("coordinator").join(s) == *target);
    let deleted = facts.checkout == super::Checkout::Behind
        && facts.inventory.removed(&facts.layout.repo, target);
    target.starts_with(&facts.layout.repo) && (resolved.is_none() || excluded || deleted)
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
    if facts.skill_collision(path) {
        return LinkState::Foreign;
    }
    if matches!(entry,Entry::Link{target:t,..} if t==target) {
        return LinkState::Current;
    }
    LinkState::Conflict
}

pub(super) fn sync(facts: &Facts, out: &mut Vec<Action>) -> BTreeSet<PathBuf> {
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
    for (path, target) in ordered(&facts.layout, &facts.inventory) {
        if managed.contains(&path) {
            continue;
        }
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
        out.push(Action::Write(facts.layout.manifest()));
    }
    managed
}
