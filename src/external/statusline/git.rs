use crate::{
    domain::statusline::Repository,
    external::{publish, usage},
};
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}
fn checkout(path: &Path) -> Option<Repository> {
    let marker = path.join(".git");
    let git = if marker.is_dir() {
        marker
    } else {
        let raw = publish::read(&marker).ok()?;
        path.join(raw.strip_prefix("gitdir:")?.trim())
            .canonicalize()
            .ok()?
    };
    let head = publish::read(&git.join("HEAD")).unwrap_or_default();
    let branch = head
        .trim()
        .strip_prefix("ref: refs/heads/")
        .unwrap_or_default()
        .to_owned();
    let mut repo = Repository {
        name: name(path),
        branch,
        ..Repository::default()
    };
    if let Ok(raw) = publish::read(&git.join("commondir"))
        && let Ok(common) = git.join(raw.trim()).canonicalize()
        && common != git
    {
        repo.tree = std::mem::replace(&mut repo.name, name(common.parent()?));
    }
    Some(repo)
}
fn remote(path: &Path, repo: &mut Repository) {
    let deadline = Instant::now() + Duration::from_secs(1);
    let git = |args: &[&str]| {
        usage::output(
            Command::new("git")
                .arg("--no-optional-locks")
                .arg("-C")
                .arg(path)
                .args(args),
            deadline,
        )
    };
    let tracking = (!repo.branch.is_empty())
        .then(|| {
            git(&[
                "for-each-ref",
                "--count=1",
                "--format=%(upstream:remotename)|%(upstream:remoteref)",
                &format!("refs/heads/{}", repo.branch),
            ])
        })
        .flatten()
        .unwrap_or_default();
    let (remote, branch) = tracking
        .split_once('|')
        .filter(|(r, _)| !matches!(*r, "" | "."))
        .unwrap_or(("origin", ""));
    repo.upstream = branch.strip_prefix("refs/heads/").unwrap_or(branch).into();
    repo.remote = git(&["remote", "get-url", "--", remote]).unwrap_or_default();
}
pub(crate) fn repository(cwd: &str, links: bool) -> Repository {
    let path = Path::new(cwd);
    if let Ok(root) = path.canonicalize()
        && let Some(mut repo) = root.ancestors().find_map(checkout)
    {
        if links {
            remote(path, &mut repo);
        }
        return repo;
    }
    Repository {
        name: name(path),
        ..Repository::default()
    }
}
