use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use super::{Action, Destination, Entry, Facts};

pub(crate) fn targets(f: &Facts) -> BTreeMap<PathBuf, PathBuf> {
    let mut links = BTreeMap::new();
    for skill in &f.skills {
        let suffix = Path::new("skills").join(skill);
        for root in [f.claude(), f.home.join(".agents"), f.plugin()] {
            links.insert(root.join(&suffix), f.repo.join(&suffix));
        }
    }
    for (kind, path) in &f.sources {
        let dest = match kind {
            Destination::Claude => f.claude().join(path),
            Destination::Bin => f.home.join(".local/bin").join(path),
            Destination::Agy(name) => f.plugin().join(name),
        };
        links.insert(dest, f.repo.join(path));
    }
    links.insert(
        f.plugin().join("rules/AGENTS.md"),
        f.claude().join("CLAUDE.md"),
    );
    links
}

fn shared_owned(f: &Facts, path: &Path, entry: &Entry) -> bool {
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
    real.starts_with(&f.repo)
        || matches!(f.entries.get(&f.claude().join("skills").join(name)),Some(Entry::Link{resolved:Some(p),..}) if p==real)
}
fn directories(
    f: &Facts,
    links: &BTreeMap<PathBuf, PathBuf>,
    out: &mut Vec<Action>,
) -> BTreeSet<PathBuf> {
    let claude = f.claude();
    let mut replaced = BTreeSet::new();
    let runtime = [
        "heavy-slots",
        "context-usage",
        "coordinator/watchers/bindings",
        "coordinator/watchers/prod-context",
    ]
    .map(|p| claude.join(p));
    for path in links
        .keys()
        .flat_map(|p| p.ancestors().skip(1))
        .chain(runtime.iter().flat_map(|p| p.ancestors()))
    {
        if path == claude || !path.starts_with(&claude) {
            continue;
        }
        if let Some(Entry::Link { resolved, .. }) = f.entries.get(path)
            && (path.starts_with(claude.join("coordinator"))
                || resolved.as_ref().is_some_and(|p| p.starts_with(&f.repo)))
        {
            replaced.insert(path.to_owned());
        }
    }
    for p in &replaced {
        if !p.ancestors().skip(1).any(|a| replaced.contains(a)) {
            out.push(Action::Backup(p.clone()));
            out.push(Action::Directory(p.clone()));
        }
    }
    for p in runtime {
        if !replaced.contains(&p)
            && (!f.entries.contains_key(&p) || p.ancestors().any(|a| replaced.contains(a)))
        {
            out.push(Action::Directory(p));
        }
    }
    replaced
}
pub(super) fn sync(f: &Facts, out: &mut Vec<Action>) {
    let links = targets(f);
    let mut managed = BTreeSet::new();
    let claude = f.claude();
    let replaced = directories(f, &links, out);
    for p in f.manifest.iter().flatten() {
        if let Some(Entry::Link {
            target, resolved, ..
        }) = f.entries.get(p)
            && !links.contains_key(p)
            && target.starts_with(&f.repo)
            && (resolved.is_none()
                || p.strip_prefix(claude.join("coordinator"))
                    .is_ok_and(|s| f.repo.join("coordinator").join(s) == *target))
        {
            out.push(Action::Remove(p.clone()));
        }
    }
    for (path, target) in links {
        if let Some(entry) = f
            .entries
            .get(&path)
            .filter(|_| !path.ancestors().any(|p| replaced.contains(p)))
        {
            if path.starts_with(f.home.join(".agents/skills")) && !shared_owned(f, &path, entry) {
                continue;
            }
            if matches!(entry,Entry::Link{target:t,..} if *t==target) {
                managed.insert(path);
                continue;
            }
            out.push(Action::Backup(path.clone()));
        }
        managed.insert(path.clone());
        out.push(Action::Link(path, target));
    }
    for skill in &f.skills {
        let old = claude.join("commands").join(format!("{skill}.md"));
        if f.entries.contains_key(&old) {
            out.push(Action::Backup(old));
        }
    }
    for path in f
        .entries
        .keys()
        .filter(|p| p.parent() == Some(&claude.join("skills")))
    {
        if let Some((_, suffix)) = path.to_string_lossy().rsplit_once(".bak.") {
            let mut parts = suffix.split('.');
            if parts
                .next()
                .is_some_and(|v| v.len() == 14 && v.bytes().all(|b| b.is_ascii_digit()))
                && parts.next().is_none_or(|n| n.parse::<u32>().is_ok())
                && parts.next().is_none()
            {
                out.push(Action::Backup(path.clone()));
            }
        }
    }
    if f.manifest.as_ref() != Some(&managed) {
        out.push(Action::Write(claude.join(".orch-links")));
    }
}
