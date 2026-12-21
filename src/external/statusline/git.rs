mod cache;
mod inputs;
use crate::{
    domain::statusline::Repository,
    external::{publish, usage},
};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}
struct Checkout<'a> {
    root: &'a Path,
    repo: Repository,
    config: PathBuf,
    dir: PathBuf,
}
fn checkout(path: &Path) -> Option<Checkout<'_>> {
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
    let mut config = git.join("config");
    if let Ok(raw) = publish::read(&git.join("commondir"))
        && let Ok(common) = git.join(raw.trim()).canonicalize()
        && common != git
    {
        config = common.join("config");
        repo.tree = std::mem::replace(&mut repo.name, name(common.parent()?));
    }
    Some(Checkout {
        root: path,
        repo,
        config,
        dir: git,
    })
}
fn deadline(start: Instant) -> Instant {
    start + Duration::from_secs(1)
}

fn git(path: &Path, args: &[&str]) -> Option<String> {
    usage::output(
        Command::new("git")
            .arg("--no-optional-locks")
            .arg("-C")
            .arg(path)
            .args(args),
        deadline(Instant::now()),
    )
}

fn remote(path: &Path, repo: &mut Repository) -> Option<()> {
    let tracking = if repo.branch.is_empty() {
        String::new()
    } else {
        git(
            path,
            &[
                "for-each-ref",
                "--count=1",
                "--format=%(upstream:remotename)|%(upstream:remoteref)",
                &format!("refs/heads/{}", repo.branch),
            ],
        )?
    };
    let (remote, branch) = upstream(&tracking);
    repo.remote = git(path, &["remote", "get-url", "--", remote])?;
    repo.upstream = branch
        .strip_prefix("refs/heads/")
        .unwrap_or_default()
        .into();
    Some(())
}

pub(crate) fn repository(cwd: &str, home: Option<&Path>) -> Repository {
    let path = Path::new(cwd);
    if let Ok(cwd) = path.canonicalize()
        && let Some(Checkout {
            root,
            mut repo,
            config,
            dir,
        }) = cwd.ancestors().find_map(checkout)
    {
        let Some(home) = home else {
            return repo;
        };
        let key = cache::Key::new(home, &config, &dir, &repo.branch);
        key.resolve(&mut repo, |r| lookup(root, home, &config, r));
        return repo;
    }
    Repository {
        name: name(path),
        ..Repository::default()
    }
}

fn lookup(
    root: &Path,
    home: &Path,
    config: &Path,
    repo: &mut Repository,
) -> Option<inputs::Inputs> {
    if legacy_remotes(config) {
        remote(root, repo)?;
        return None;
    }
    let discovered = inputs::Inputs::discover(root, home);
    if let Some((files, false)) = discovered {
        return Some(files);
    }
    remote(root, repo)?;
    discovered.map(|(files, _)| files)
}

fn legacy_remotes(config: &Path) -> bool {
    ["branches", "remotes"].iter().any(|name| {
        std::fs::read_dir(config.with_file_name(name))
            .is_ok_and(|mut entries| entries.next().is_some())
    })
}

fn upstream(tracking: &str) -> (&str, &str) {
    tracking
        .split_once('|')
        .filter(|(r, _)| !matches!(*r, "" | "."))
        .unwrap_or(("origin", ""))
}

#[cfg(test)]
mod tests;
