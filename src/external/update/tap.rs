use super::{CHECK_INTERVAL, brew, locks, run, state};
use crate::external::popup::now;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};
use subprocess::Exec;

const MAX_TAPS: usize = 64;

#[derive(Deserialize, Serialize)]
struct Refresh {
    at: f64,
    error: Option<String>,
}

pub(super) fn refresh(
    root: Option<&Path>,
    name: &str,
    seconds: u64,
    applying: bool,
) -> io::Result<()> {
    let repo = repository(root, name, seconds)?;
    let dir = state::home_folder()?;
    fs::create_dir_all(&dir)?;
    let _lock = locks::wait(&dir, "update-tap.lock", locks::TAP_WAIT).map_err(locks::busy)?;
    let path = dir.join("update-taps.json");
    let at = now();
    let mut entries = recent_refreshes(&path, at);
    if let Some(entry) = entries
        .get(&repo)
        .filter(|r| !applying || r.error.is_none())
    {
        return entry
            .error
            .as_ref()
            .map_or(Ok(()), |e| Err(io::Error::other(e.clone())));
    }
    entries.remove(&repo);
    if entries.len() >= MAX_TAPS {
        return Err(io::Error::other("Too many Homebrew taps checked recently"));
    }
    entries.insert(repo.clone(), Refresh::pending(at));
    state::write(&path, &entries)?;
    let result = pull(&repo, seconds);
    entries.insert(
        repo,
        Refresh {
            at,
            error: result.as_ref().err().map(ToString::to_string),
        },
    );
    state::write(&path, &entries)?;
    result
}

fn recent_refreshes(path: &Path, at: f64) -> BTreeMap<PathBuf, Refresh> {
    let mut entries: BTreeMap<PathBuf, Refresh> =
        serde_json::from_value(state::read(path)).unwrap_or_default();
    entries.retain(|_, entry| (0.0..CHECK_INTERVAL).contains(&(at - entry.at)));
    entries
}

fn repository(root: Option<&Path>, name: &str, seconds: u64) -> io::Result<PathBuf> {
    if name.starts_with('-') || !name.contains('/') {
        return Err(io::Error::other("Homebrew returned an invalid orch tap"));
    }
    let bytes = run(
        brew::command(root).args(["--repo", name]),
        seconds,
        "brew --repo",
    )?;
    let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let repo = Path::new(text.trim_end_matches('\n'));
    if !repo.is_absolute() || !repo.join(".git").exists() {
        return Err(io::Error::other(
            "The Homebrew orch tap is not a local Git repository",
        ));
    }
    repo.canonicalize()
}

fn pull(repo: &Path, seconds: u64) -> io::Result<()> {
    run(
        Exec::cmd("git")
            .arg("-C")
            .arg(repo)
            .args([
                "pull",
                "--ff-only",
                "--no-rebase",
                "--no-tags",
                "--no-recurse-submodules",
            ])
            .env("GIT_TERMINAL_PROMPT", "0")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_COMMON_DIR")
            .env_remove("GIT_INDEX_FILE"),
        seconds,
        "Refresh Homebrew orch tap",
    )?;
    Ok(())
}

impl Refresh {
    fn pending(at: f64) -> Self {
        Self {
            at,
            error: Some("The Homebrew tap refresh was interrupted".into()),
        }
    }
}
