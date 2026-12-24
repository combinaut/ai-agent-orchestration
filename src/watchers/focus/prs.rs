use crate::{
    domain::{
        open_work::{Git, Work, owners},
        reviews::github::{Gh, Request, Time},
    },
    external::{github, open_work::Local},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};
type Heads = BTreeSet<(String, String)>;
pub(super) struct Pulls<G = Local, C = github::Client> {
    repos: BTreeMap<String, Option<Heads>>,
    client: Option<C>,
    end: Time,
    git: G,
}
impl Pulls {
    pub(super) fn new() -> Self {
        Self {
            repos: BTreeMap::new(),
            client: github::Client::new().ok(),
            end: github::now().after(80.),
            git: Local(Instant::now() + Duration::from_secs(80)),
        }
    }
}

impl<G: Git, C: Gh> Pulls<G, C> {
    pub(super) fn open(&mut self, work: &Work, owner: &str) -> bool {
        work.workspaces
            .iter()
            .filter(|w| w.owner.as_deref() == Some(owner))
            .any(|w| {
                let tree = &w.tree;
                if tree.gone {
                    return true;
                }
                tree.checkout
                    .as_deref()
                    .zip(tree.repo_root.as_deref())
                    .is_some_and(|(path, root)| self.branch(path, root))
            })
    }
    fn branch(&mut self, path: &str, root: &str) -> bool {
        self.matching(path, root).unwrap_or(true)
    }
    fn matching(&mut self, path: &str, root: &str) -> Option<bool> {
        let Some(origin) = owners::github_remote(&self.git, root, "origin").ok()? else {
            return Some(false);
        };
        let branch = self.git.query(path, &["branch", "--show-current"]).ok()?;
        if branch.is_empty() {
            return Some(false);
        }
        let key = (origin.split_once('/')?.0.to_lowercase(), branch);
        if self.lookup(&origin)?.contains(&key) {
            return Some(true);
        }
        let Some(upstream) = owners::github_remote(&self.git, root, "upstream").ok()? else {
            return Some(false);
        };
        Some(self.lookup(&upstream)?.contains(&key))
    }
    fn lookup(&mut self, repo: &str) -> Option<&Heads> {
        if !self.repos.contains_key(repo) && self.repos.len() < 20 {
            let data = self.fetch(repo);
            self.repos.insert(repo.into(), data);
        }
        self.repos.get(repo)?.as_ref()
    }
    fn fetch(&self, repo: &str) -> Option<Heads> {
        let args = [
            "pr",
            "list",
            "-R",
            repo,
            "--state",
            "open",
            "--json",
            "headRefName,headRepositoryOwner",
            "--limit",
            "200",
        ]
        .map(str::to_owned);
        let now = github::now();
        let result = self
            .client
            .as_ref()?
            .invoke(&Request {
                args: &args,
                input: None,
                caller: "orch-watch",
                deadline: now.after(self.end.left(now).min(30.)),
                base: 60.,
                jitter: github::jitter(1., 5.),
            })
            .ok()?;
        if result.code != 0 {
            return None;
        }
        let rows: Vec<Value> = serde_json::from_slice(&result.stdout).ok()?;
        heads(&rows)
    }
}
#[cfg(test)]
#[path = "pull_tests.rs"]
mod tests;
fn heads(rows: &[Value]) -> Option<Heads> {
    if rows.len() >= 200 {
        return None;
    }
    rows.iter()
        .filter(|r| !r["headRepositoryOwner"].is_null())
        .map(|r| {
            Some((
                r["headRepositoryOwner"]["login"].as_str()?.to_lowercase(),
                r["headRefName"].as_str()?.to_owned(),
            ))
        })
        .collect()
}
