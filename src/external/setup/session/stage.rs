use super::super::checkout;
use super::{Error, Path, apply, child};
use std::os::unix::fs::MetadataExt;

pub(super) fn stage(repo: &Path) -> Result<Option<tempfile::TempDir>, Error> {
    let url = checkout::url();
    if repo.join(".git").exists() {
        return update(repo, &url);
    }
    if repo.try_exists()? {
        return Err(Error::Refused(format!(
            "{} is not a git clone",
            repo.display()
        )));
    }
    let root = repo
        .ancestors()
        .find(|p| p.is_dir())
        .ok_or_else(|| Error::Refused("missing parent".into()))?;
    let temp = std::env::temp_dir();
    let device = root.metadata()?.dev();
    let stage = if temp.metadata().is_ok_and(|m| m.dev() == device) {
        temp.as_path()
    } else {
        root
    };
    let dir = tempfile::Builder::new()
        .prefix("orch-setup-")
        .tempdir_in(stage)?;
    let result = child::run("git", |c| {
        c.args(["clone", "-q", "--", &url]).arg(dir.path())
    })?;
    apply::check("git clone", &result)?;
    Ok(Some(dir))
}

fn update(repo: &Path, url: &str) -> Result<Option<tempfile::TempDir>, Error> {
    checkout::validate_origin(repo, url)?;
    if current(repo)? {
        return Ok(None);
    }
    if !repo.join(".git").is_dir() || repo.join(".git").is_symlink() {
        return Err(Error::Refused(
            "Update this linked checkout with Git first.".into(),
        ));
    }
    let dir = tempfile::Builder::new()
        .prefix("orch-update-")
        .tempdir_in(apply::parent(repo)?)?;
    super::super::transaction::copy_tree(repo, &dir.path().join("checkout"))?;
    checkout::fetch(&dir.path().join("checkout"), url)?;
    Ok(Some(dir))
}

pub(super) fn root(stage: Option<&tempfile::TempDir>) -> Option<std::path::PathBuf> {
    stage.map(|dir| {
        let checkout = dir.path().join("checkout");
        if checkout.join(".git").is_dir() {
            checkout
        } else {
            dir.path().to_owned()
        }
    })
}

fn current(repo: &Path) -> Result<bool, Error> {
    use super::git;
    let upstream = git(
        repo,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )?;
    let Some(branch) = upstream.trim().strip_prefix("origin/") else {
        return Ok(true);
    };
    let remote = git(
        repo,
        &["ls-remote", "origin", &format!("refs/heads/{branch}")],
    )?;
    let head = git(repo, &["rev-parse", "HEAD"])?;
    Ok(remote.split_whitespace().next() == Some(head.trim())
        && git(repo, &["rev-parse", "@{u}"])? == head)
}
