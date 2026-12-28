use super::{Read, Result, Task, command::capture, error};
use crate::{domain::reviews::dispatch::fork, external::reviews::list::clones};
use std::{fs, path::PathBuf};
use subprocess::Exec;
pub(super) struct Checkout {
    pub path: PathBuf,
    pub base: String,
    pub remote: &'static str,
    pub rules: String,
}
fn git(task: &Task<'_>, args: &[&str]) -> Result<String> {
    capture(
        Exec::cmd("git")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args([
                "-C",
                task.cwd,
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "core.fsmonitor=false",
            ])
            .args(args.iter().copied()),
        45,
    )?
    .success()
}
fn fetch_fork(task: &Task<'_>, api: &Read<'_>, endpoint: &str) -> Result<()> {
    let raw = api
        .text(&[
            "api",
            endpoint,
            "--jq",
            r#"[.head.repo.owner.login // "-", .head.repo.name // "-", .head.ref // "-"] | @tsv"#,
        ])
        .unwrap_or_default();
    fork_head(task, &raw)
}
fn fork_head(task: &Task<'_>, raw: &str) -> Result<()> {
    let mut parts = raw.split('\t');
    let owner = parts.next().filter(|s| !s.is_empty()).unwrap_or("unknown");
    let repo = parts.next().unwrap_or("unknown");
    let branch = parts.next().unwrap_or("unknown");
    if fork(owner, repo, branch) && git(task, &["check-ref-format", "--branch", branch]).is_ok() {
        let _ = git(
            task,
            &[
                "fetch",
                "-q",
                "--",
                &format!("https://github.com/{owner}/{repo}.git"),
                &format!("refs/heads/{branch}"),
            ],
        );
    }
    git(
        task,
        &["cat-file", "-e", &format!("{}^{{commit}}", task.sha)],
    )
    .map_err(|_| {
        error(format!(
            "HEAD FAILED {} not fetchable from pull/{}/head or {owner}/{repo}:{branch}",
            task.sha, task.number
        ))
    })?;
    Ok(())
}
fn branch(task: &Task<'_>, api: &Read<'_>, endpoint: &str, remote: &str) -> Result<String> {
    let base = api.text(&["api", endpoint, "--jq", ".base.ref"])?;
    git(task, &["check-ref-format", "--branch", &base])?;
    git(task, &["fetch", "-q", "--", remote, &base])?;
    Ok(base)
}
pub(super) fn create(task: &Task<'_>, api: &Read<'_>) -> Result<Checkout> {
    let endpoint = format!("repos/{}/pulls/{}", task.repo, task.number);
    let failure = |remote: &str| {
        error(format!(
            "BASE FAILED could not fetch the base branch of {} (remote {remote}); prompt not sent",
            task.url
        ))
    };
    let remote = clones::remote(task.cwd, task.repo).map_err(|_| failure("none"))?;
    let base = branch(task, api, &endpoint, remote).map_err(|_| failure(remote))?;
    let object = format!("{}^{{commit}}", task.sha);
    if git(task, &["cat-file", "-e", &object]).is_err() {
        let _ = git(
            task,
            &["fetch", "-q", remote, &format!("pull/{}/head", task.number)],
        );
    }
    if git(task, &["cat-file", "-e", &object]).is_err() {
        fetch_fork(task, api, &endpoint)?;
    }
    add(task, remote, base)
}
fn add(task: &Task<'_>, remote: &'static str, base: String) -> Result<Checkout> {
    let root = super::super::cache_root()
        .ok_or_else(|| error("missing HOME"))?
        .join("review-prs/worktrees");
    fs::create_dir_all(&root)?;
    let path = root.canonicalize()?.join(task.agent);
    if path.try_exists()? {
        return Err(error(format!(
            "WORKTREE FAILED existing path {}. Inspect it and use git worktree remove on the path when clean.",
            path.display()
        )));
    }
    let rules = rules(task, &format!("{remote}/{base}"))?;
    attach(task, &path)?;
    println!("WORKTREE {}", path.display());
    Ok(Checkout {
        path,
        base,
        remote,
        rules,
    })
}
fn rules(task: &Task<'_>, base: &str) -> Result<String> {
    let text = git(task, &["show", &format!("{base}:.orchestration.toml")]).unwrap_or_default();
    let values = crate::domain::settings::committed(base, &text).map_err(error)?;
    let mut lines = String::new();
    if values.get("ORCH_BIG_REPO").is_some_and(|s| s == "1") {
        lines.push_str("\n- Limit rg to touched directories. Never use git grep or git cat-file --batch over a commit tree.");
    }
    if values.get("ORCH_LEGACY_SCAN").is_some_and(|s| s == "1") {
        lines.push_str("\n- Check every added line against committed legacy rules. Request changes on new legacy usage except a named bridge linked to a ticket.");
    }
    Ok(lines)
}
impl Checkout {
    pub(super) fn remove(&self, task: &Task<'_>) -> Result<()> {
        let result = git(
            task,
            &[
                "worktree",
                "remove",
                self.path
                    .to_str()
                    .ok_or_else(|| error("invalid worktree path"))?,
            ],
        );
        if let Err(e) = result {
            println!("LEFT OPEN {}: {e}", self.path.display());
            return Ok(());
        }
        println!("REMOVED {}", self.path.display());
        Ok(())
    }
}

fn attach(task: &Task<'_>, path: &std::path::Path) -> Result<()> {
    git(
        task,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            path.to_str()
                .ok_or_else(|| error("invalid worktree path"))?,
            task.sha,
        ],
    )?;
    Ok(())
}
