use super::{Error, Layout, Path, conflict, fs, parent, paths, symlink};

pub(in crate::external::setup) const DIRS: &[&str] = &[
    "repo-snippets",
    "status",
    "state/signals",
    "state/questions",
    "state/todo/todo-answers",
    "state/updates",
    "state/gates",
    "state/sidebar",
    "logs/watchers",
    "logs/guard",
    "logs/pr-tabs",
    "logs/setup",
];

pub(super) fn optional(layout: &Layout, dest: &Path) -> bool {
    let Ok(name) = dest.strip_prefix(&layout.orch) else {
        return false;
    };
    matches!(
        name.to_str(),
        Some(
            "notes/notes.md"
                | "notes/notes.lock"
                | "state/todo/user-todo-state.json"
                | "state/todo/user-todo-state.lock"
                | "state/todo/user-todo.md"
                | "state/todo/user-todo.state.json"
                | "state/todo/user-todo.state.json.lock"
                | "state/usage/usage-ledger.tsv"
                | "state/usage/statusline-blocks"
                | "state/usage/usage-cache.json"
                | "state/usage/usage-cache.lock"
                | "state/quota/quota-popup.json"
                | "state/quota/quota-popup.lock"
                | "state/open-work/open-work.json"
                | "state/legacy/legacy-map.tsv"
                | "logs/guard/guard-bash.log"
                | "logs/pr-tabs/host.log"
                | "logs/pr-tabs/host.log.1"
                | "state/pr-tabs/owners.json"
        )
    )
}

pub(super) fn preflight(layout: &Layout) -> Result<(), Error> {
    for dir in DIRS {
        let target = layout.orch.join(dir);
        super::check_parent(layout, &target)?;
        if target.is_symlink() && !super::staged(&target)
            || !target.is_symlink() && target.try_exists()? && !target.is_dir()
        {
            return Err(conflict(&target));
        }
    }
    Ok(())
}

pub(super) fn check_target(
    layout: &Layout,
    old: &Path,
    dest: &Path,
    done: bool,
) -> Result<(), Error> {
    if dest.is_symlink() {
        if dest.ends_with("settings.toml") {
            return Ok(());
        }
        return Err(conflict(dest));
    }
    if !done
        && !dest.try_exists()?
        && super::journal::recorded(layout, old)?
        && !optional(layout, dest)
    {
        return Err(conflict(dest));
    }
    Ok(())
}

pub(super) fn linked_parent(layout: &Layout, old: &Path) -> Result<bool, Error> {
    let dir = parent(old)?;
    Ok(dir != layout.claude() && dir.is_symlink())
}

pub(super) fn missing(layout: &Layout) -> Result<bool, Error> {
    for name in DIRS.iter().copied().chain(["reports"]) {
        if !layout.orch.join(name).try_exists()? {
            return Ok(true);
        }
    }
    for (old, dest) in paths::candidates(layout)? {
        if super::rotated(layout, &old, &dest)? {
            return Ok(true);
        }
        if !old.is_symlink()
            && !old.try_exists()?
            && !dest.is_symlink()
            && (dest.try_exists()?
                || optional(layout, &dest)
                || layout.runtime_dirs().contains(&dest)
                || dest == layout.orch.join("settings.toml")
                    && super::variable("ORCH_CONFIG").is_none())
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(in crate::external::setup) fn available(layout: &Layout, dest: &Path) -> Result<bool, Error> {
    let created = DIRS
        .iter()
        .any(|name| layout.orch.join(name).starts_with(dest));
    Ok(!dest.is_symlink() && (created || dest.try_exists()? || optional(layout, dest)))
}

pub(super) fn install(layout: &Layout, backup: &Path) -> Result<(), Error> {
    preflight(layout)?;
    for dir in DIRS {
        fs::create_dir_all(layout.orch.join(dir))?;
    }
    for (old, dest) in paths::candidates(layout)? {
        if !available(layout, &dest)? {
            continue;
        }
        if old.is_symlink() && fs::read_link(&old)? == dest {
            continue;
        }
        if linked_parent(layout, &old)? {
            return Err(conflict(&old));
        }
        fs::create_dir_all(parent(&old)?)?;
        fs::create_dir_all(parent(&dest)?)?;
        activate(layout, &old, &dest, backup)?;
    }
    Ok(())
}

fn activate(layout: &Layout, old: &Path, dest: &Path, backup: &Path) -> Result<(), Error> {
    if super::rotated(layout, old, dest)? {
        super::journal::alias(layout, old, dest)?;
        let temp = tempfile::tempdir_in(parent(old)?)?;
        symlink(dest, temp.path().join("alias"))?;
        return Ok(fs::rename(temp.path().join("alias"), old)?);
    }
    match create(layout, old, dest) {
        Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if old.is_symlink() || !old.is_file() {
                return Err(conflict(old));
            }
            if super::runtime::pair(layout, old, dest) {
                return super::runtime::merge(layout, old, dest, backup);
            }
            if optional(layout, dest) && !dest.is_symlink() && !dest.try_exists()? {
                return super::transfer(layout, old, dest, backup);
            }
            Err(conflict(old))
        }
        result => result,
    }
}

pub(super) fn create(layout: &Layout, old: &Path, dest: &Path) -> Result<(), Error> {
    super::journal::alias(layout, old, dest)?;
    match symlink(dest, old) {
        Err(e)
            if e.kind() == std::io::ErrorKind::AlreadyExists
                && !old.is_symlink()
                && paths::usage_cache(layout, old, dest) =>
        {
            super::runtime::cache(layout, old, dest)
        }
        result => Ok(result?),
    }
}
