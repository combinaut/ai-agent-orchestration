use crate::{
    domain::{
        open_work::{Git, owners},
        reviews::github::{Gh, Request, Time},
    },
    external::{github, open_work::Local},
};
use serde_json::Value;
use std::{path::Path, time::Instant};

#[derive(Default, Copy, Clone)]
pub(crate) struct Open {
    pub any: bool,
    pub requested: bool,
}
pub(crate) fn check(cwd: &str, client: &impl Gh, end: Time, until: Instant) -> Option<Open> {
    if cwd.is_empty() {
        return None;
    }
    let git = Local(until);
    let path = git.query(cwd, &["rev-parse", "--absolute-git-dir"]).ok()?;
    if stopped(Path::new(&path)) {
        return None;
    }
    let branch = match git.query(cwd, &["symbolic-ref", "--quiet", "--short", "HEAD"]) {
        Ok(name) => name,
        Err(e) if e.code == Some(1) => return Some(Open::default()),
        Err(_) => return None,
    };
    let repos = owners::github_remotes(&git, cwd).ok()?;
    let mut result = Open::default();
    for repo in &repos {
        let owner = repos.first()?.split_once('/')?.0;
        let rows = fetch(client, end, repo, &branch)?;
        inspect(&mut result, &rows, owner)?;
    }
    Some(result)
}
fn stopped(dir: &Path) -> bool {
    [
        "rebase-merge",
        "rebase-apply",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "BISECT_LOG",
    ]
    .iter()
    .any(|s| dir.join(s).try_exists().unwrap_or(true))
}
fn fetch(client: &impl Gh, end: Time, repo: &str, branch: &str) -> Option<Vec<Value>> {
    let args = [
        "pr",
        "list",
        "--repo",
        repo,
        "--head",
        branch,
        "--state",
        "open",
        "--json",
        "number,headRepositoryOwner,reviewRequests,isDraft,reviewDecision",
    ]
    .map(str::to_owned);
    let now = github::now();
    let reply = client
        .invoke(&Request {
            args: &args,
            input: None,
            caller: "orch-watch",
            base: 60.,
            jitter: github::jitter(1., 5.),
            deadline: now.after(end.left(now).min(10.)),
        })
        .ok()?;
    if reply.code != 0 {
        return None;
    }
    serde_json::from_slice(&reply.stdout).ok()
}
fn inspect(open: &mut Open, rows: &[Value], owner: &str) -> Option<()> {
    for pr in rows {
        if !pr["headRepositoryOwner"]["login"]
            .as_str()?
            .eq_ignore_ascii_case(owner)
        {
            continue;
        }
        open.any = true;
        if pr["isDraft"] == false
            && pr["reviewDecision"] != "CHANGES_REQUESTED"
            && pr["reviewRequests"].as_array()?.iter().any(human)
        {
            open.requested = true;
        }
    }
    Some(())
}
fn human(r: &Value) -> bool {
    r["login"]
        .as_str()
        .is_some_and(|login| !login.ends_with("[bot]") && !login.eq_ignore_ascii_case("copilot"))
        || r["slug"].is_string()
}
