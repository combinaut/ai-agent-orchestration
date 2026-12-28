use crate::domain::setup::{Action, Entry, Facts};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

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

pub(super) fn directories(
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
