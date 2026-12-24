use super::{Error, Path, PathBuf, Settings, child, git, read};
use crate::domain::{settings::repo, statusline::web};

const LOCAL: &str = ".orchestration.local.toml";

pub(super) fn locate(settings: &mut Settings) -> Result<(), Error> {
    let Some(watched) = settings.legacy_values.get("ORCH_GIT_WATCH_REPOS") else {
        return Ok(());
    };
    let clones: Vec<_> = watched
        .split_whitespace()
        .map(PathBuf::from)
        .filter(|p| p.join(".git").exists())
        .collect();
    for remote in ["origin", "upstream"] {
        for_remote(settings, &clones, remote)?;
    }
    Ok(())
}

fn for_remote(settings: &mut Settings, clones: &[PathBuf], remote: &str) -> Result<(), Error> {
    for clone in clones {
        let Ok(url) = git(clone, &["remote", "get-url", remote]) else {
            continue;
        };
        let Some(url) = web(url.trim()) else {
            continue;
        };
        let Some(name) = url.strip_prefix("https://github.com/") else {
            continue;
        };
        let key = PathBuf::from(format!("repo-snippets/{name}.toml"));
        if let Some(body) = settings.snippets.remove(&key) {
            place(settings, clone, name, key, body)?;
        }
    }
    Ok(())
}

fn place(
    settings: &mut Settings,
    clone: &Path,
    name: &str,
    key: PathBuf,
    body: String,
) -> Result<(), Error> {
    let git_dir = common_dir(clone)?;
    let main = git_dir
        .parent()
        .filter(|_| git_dir.ends_with(".git"))
        .ok_or_else(|| Error::Refused(format!("cannot locate checkout for {name}")))?;
    let local = main.join(LOCAL);
    if settings.originals.contains_key(&local) {
        settings.snippets.insert(key, body);
        return Ok(());
    }
    if occupied(main, &local)? {
        if matches_layer(&local, &body) {
            settings.notices.push(format!(
                "kept {} (already has the converted {name} settings)",
                local.display()
            ));
        } else {
            settings.notices.push(format!(
                "kept {} (yours, not merged); merge the snippet below by hand",
                local.display()
            ));
            settings.snippets.insert(key, body);
        }
        return Ok(());
    }
    exclude(settings, main, &git_dir)?;
    settings
        .notices
        .push(format!("created {} ({name})", local.display()));
    settings.originals.insert(local.clone(), None);
    settings.snippets.insert(local, body);
    Ok(())
}
fn occupied(main: &Path, local: &Path) -> Result<bool, Error> {
    Ok(local.try_exists()?
        || local.is_symlink()
        || !git(main, &["ls-files", "--", LOCAL])?.is_empty())
}
fn matches_layer(path: &Path, body: &str) -> bool {
    if path.is_symlink() || !path.is_file() {
        return false;
    }
    let Ok(old) = read(path).and_then(|s| Ok(repo(LOCAL, &s, true)?)) else {
        return false;
    };
    repo(LOCAL, body, true).is_ok_and(|values| values.iter().all(|(k, v)| old.get(k) == Some(v)))
}
fn exclude(settings: &mut Settings, main: &Path, git_dir: &Path) -> Result<(), Error> {
    let ignored = child::run("git", |c| {
        c.arg("-C")
            .arg(main)
            .args(["check-ignore", "-q", "--", LOCAL])
    })?;
    if ignored.status.success() {
        return Ok(());
    }
    if ignored.status.code() != Some(1) {
        return Err(Error::Probe("cannot check Git ignore rules".into()));
    }
    let path = git_dir.join("info/exclude");
    if path.is_symlink() || git_dir.join("info").is_symlink() {
        return Err(Error::Refused(format!(
            "refusing linked {}",
            path.display()
        )));
    }
    let original = path.try_exists()?.then(|| read(&path)).transpose()?;
    let mut text = original.clone().unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(LOCAL);
    text.push('\n');
    settings.originals.insert(path.clone(), original);
    settings.snippets.insert(path, text);
    settings.notices.push(format!(
        "added {LOCAL} to the info/exclude of {}",
        main.display()
    ));
    Ok(())
}
#[cfg(test)]
mod tests;
fn common_dir(clone: &Path) -> Result<PathBuf, Error> {
    let common = git(
        clone,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Ok(Path::new(common.trim_end()).canonicalize()?)
}
