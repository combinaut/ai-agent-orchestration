use super::super::checkout;
use super::{Error, Path, apply, child};
use std::os::unix::fs::MetadataExt;

pub(super) fn stage(repo: &Path) -> Result<Option<tempfile::TempDir>, Error> {
    let url = checkout::url();
    if repo.join(".git").exists() {
        checkout::fetch(repo, &url)?;
        return Ok(None);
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
