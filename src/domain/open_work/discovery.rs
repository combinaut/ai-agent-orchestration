use super::{Git, Result, Work};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

static REMOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
r"(?i)^(?:[a-z][a-z0-9+.-]*://(?:[^@/\s]+@)?github\.com(?::\d+)?/|(?:[^@/\s]+@)?github\.com:/?)",
r"([^/\s]+/[^/\s]+?)(?:\.git)?/?$")).unwrap_or_else(|_|unreachable!())
});

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Found {
    pub clones: Vec<String>,
    pub repos: Vec<String>,
}
pub(crate) struct Discovery {
    pub found: Found,
    pub failed: Vec<String>,
}
impl Found {
    pub(crate) fn merge(&mut self, previous: Self) {
        self.repos = previous
            .repos
            .into_iter()
            .chain(std::mem::take(&mut self.repos))
            .map(|s| (s.to_lowercase(), s))
            .collect::<BTreeMap<_, _>>()
            .into_values()
            .collect();
    }
}
pub(super) struct RepoName(String);
impl RepoName {
    pub(super) fn key(&self) -> String {
        self.0.to_lowercase()
    }
    fn record(self, repos: &mut BTreeMap<String, String>) {
        repos.entry(self.key()).or_insert(self.0);
    }
}
pub(super) enum Remote {
    Gone,
    Other,
    Github(RepoName),
}
pub(super) fn remote(git: &impl Git, clone: &str, name: &str) -> Result<Remote> {
    match git.query(clone, &["remote", "get-url", name]) {
        Ok(url) => Ok(REMOTE
            .captures(&url)
            .map_or(Remote::Other, |m| Remote::Github(RepoName(m[1].into())))),
        Err(e) if e.gone() => Ok(Remote::Gone),
        Err(e) if e.detail.to_lowercase().contains("no such remote") => Ok(Remote::Other),
        Err(e) => Err(e.unreadable(name, clone)),
    }
}
pub(crate) fn discover(work: &Work, git: &impl Git) -> Result<Discovery> {
    let roots = work
        .workspaces
        .iter()
        .filter_map(|r| r.tree.repo_root.as_deref())
        .filter(|p| !p.is_empty())
        .collect::<BTreeSet<_>>();
    let mut clones = Vec::new();
    let mut repos = BTreeMap::new();
    let mut failed = Vec::new();
    for root in roots {
        let origin = remote(git, root, "origin")?;
        if matches!(origin, Remote::Gone) {
            continue;
        }
        clones.push(root.to_owned());
        let Remote::Github(name) = origin else {
            continue;
        };
        name.record(&mut repos);
        upstream(git, root, &mut repos, &mut failed);
    }
    let found = Found {
        clones,
        repos: repos.into_values().collect(),
    };
    Ok(Discovery { found, failed })
}
fn upstream(
    git: &impl Git,
    root: &str,
    repos: &mut BTreeMap<String, String>,
    failed: &mut Vec<String>,
) {
    match remote(git, root, "upstream") {
        Ok(Remote::Github(name)) => {
            name.record(repos);
        }
        Err(e) => failed.push(e.to_string()),
        _ => (),
    }
}
