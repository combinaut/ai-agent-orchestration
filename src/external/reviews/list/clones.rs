use super::{Result, error, ledger};
use crate::{
    domain::open_work::{Git, matches_remote},
    external::{open_work::Local, paths::Paths},
};
use serde_json::Value;
use std::{
    path::Path,
    time::{Duration, Instant},
};
const REMOTES: [&str; 2] = ["origin", "upstream"];
pub(crate) fn remote(cwd: &str, repo: &str) -> Result<&'static str> {
    if !Path::new(cwd).is_dir() {
        return Err(error(format!("directory does not exist: {cwd}")));
    }
    if repo.is_empty() {
        return Err(error("specify --repo owner/repo"));
    }
    let git = Local(Instant::now() + Duration::from_secs(10));
    REMOTES
        .into_iter()
        .find(|s| matches_remote(&git, cwd, s, repo))
        .ok_or_else(|| error(format!("no remote of {cwd} is {repo}")))
}
pub(super) struct Clones {
    git: Local,
    known: Vec<String>,
    home: String,
    current: Option<String>,
}
impl Clones {
    pub(super) fn new() -> Result<Self> {
        let claude = Paths::for_settings().map_err(error)?.claude;
        let file = claude.runtime_file(claude.root().join("coordinator/open-work.json"));
        let saved = ledger::read(&file).ok().flatten().unwrap_or_default();
        let known = saved["clones"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        let git = Local(Instant::now() + Duration::from_secs(45));
        let current = git.query(".", &["rev-parse", "--show-toplevel"]).ok();
        Ok(Self {
            git,
            known,
            home: claude.home().display().to_string(),
            current,
        })
    }
    pub(super) fn find(&self, repo: &str) -> Option<String> {
        let (_, name) = repo.split_once('/')?;
        let projects = [
            format!("{}/Projects/{repo}", self.home),
            format!("{}/Projects/{name}", self.home),
        ];
        let paths = self.known.iter().chain(&projects).chain(&self.current);
        REMOTES.into_iter().find_map(|remote| {
            paths
                .clone()
                .find(|path| {
                    Path::new(path).join(".git").exists()
                        && matches_remote(&self.git, path, remote, repo)
                })
                .cloned()
        })
    }
}
