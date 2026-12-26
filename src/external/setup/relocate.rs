use super::{Error, Facts, Layout, Path, PathBuf, apply::parent, fs, list, read, variable};
pub(super) use aliases::{DIRS, available};
pub(super) use paths::{candidates, rotated};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::os::unix::fs::{MetadataExt, symlink};
mod monitor;
mod pause;
pub(crate) use pause::session_note;
pub(super) use pause::{owner, pause, plan};
pub(super) use pause::{recover, resume};
mod aliases;

mod journal;
mod legacy;
pub(super) use legacy::migrate;
mod paths;
mod runtime;
pub(super) use runtime::{displaced, pair};

pub(super) fn manifest(layout: &Layout) -> Result<Option<super::BTreeSet<PathBuf>>, Error> {
    super::files::manifest(&input(
        &layout.claude().join(".orch-links"),
        &layout.manifest(),
        &layout.orch,
    )?)
}

fn conflict(p: &Path) -> Error {
    Error::Refused(format!(
        "Check the path at {}. Setup cannot safely move it.",
        p.display()
    ))
}

pub(super) fn complete(root: &Path) -> Result<bool, Error> {
    root.join("setup/journal/complete")
        .try_exists()
        .map_err(Error::from)
}

fn staged(p: &Path) -> bool {
    fs::read_link(p).is_ok_and(|target| target == p)
}

pub(super) fn input(old: &Path, dest: &Path, root: &Path) -> Result<PathBuf, Error> {
    if complete(root)? || variable("ORCH_CONFIG").is_some() && old.ends_with("orchestration.toml") {
        return Ok(dest.into());
    }
    if !old.is_symlink() && old.try_exists()? {
        return Ok(old.into());
    }
    Ok(dest.into())
}

pub(super) fn original(facts: &Facts) -> Result<Option<String>, Error> {
    let path = input(
        &facts.layout.claude().join("orchestration.toml"),
        &facts.settings.path,
        &facts.layout.orch,
    )?;
    path.is_file().then(|| read(&path)).transpose()
}

pub(super) fn validate(layout: &Layout) -> Result<(), Error> {
    let root = &layout.orch;
    if root.starts_with(layout.claude()) || layout.claude().starts_with(root) {
        return Err(conflict(root));
    }
    for dir in [
        root.clone(),
        root.join("setup"),
        root.join("setup/journal"),
        root.join("setup/backups"),
        root.join("setup/backups/migration"),
        root.join("releases"),
        root.join("setup/journal/complete"),
        root.join("setup/journal/services"),
        root.join("setup/journal/monitor"),
        crate::external::sidebar::pending_sidebar(root),
        root.join("setup/journal/restart"),
    ] {
        if dir.is_symlink() {
            return Err(conflict(&dir));
        }
    }
    paths::validate_sources(layout)
}

fn check_parent(layout: &Layout, dest: &Path) -> Result<(), Error> {
    for dir in parent(dest)?
        .ancestors()
        .take_while(|p| p.starts_with(&layout.orch))
    {
        if dir.is_symlink() || dir.try_exists()? && !dir.is_dir() {
            return Err(conflict(dir));
        }
    }
    Ok(())
}

fn pending(layout: &Layout, old: &Path, dest: &Path, done: bool) -> Result<bool, Error> {
    check_parent(layout, dest)?;
    if old.is_symlink() {
        paths::check_link(layout, old, dest, done)?;
        return Ok(false);
    }
    if !old.try_exists()? {
        aliases::check_target(layout, old, dest, done)?;
        return Ok(false);
    }
    if done {
        return Err(Error::Refused(format!(
            "Compare the old path {} with {}. Save any edits from the old path, move it aside and run orch setup again.",
            old.display(),
            dest.display()
        )));
    }
    if aliases::linked_parent(layout, old)? || old.starts_with(dest) || dest.starts_with(old) {
        return Err(conflict(old));
    }
    if staged(dest) {
        journal::verify(layout, old, dest)?;
    } else if dest.is_symlink() || dest.try_exists()? && !runtime::compatible(layout, old, dest)? {
        return Err(conflict(dest));
    }
    let meta = old.metadata()?;
    let ancestor = parent(dest)?
        .ancestors()
        .find(|p| p.exists())
        .ok_or_else(|| conflict(dest))?;
    if !meta.is_dir() && !meta.is_file() || meta.dev() != ancestor.metadata()?.dev() {
        return Err(conflict(old));
    }
    Ok(true)
}

pub(super) fn inspect(layout: &Layout) -> Result<paths::Pairs, Error> {
    validate(layout)?;

    let done = complete(&layout.orch)?;
    if !done {
        aliases::preflight(layout)?;
    }
    let mut moves = vec![];
    for (old, dest) in paths::candidates(layout)? {
        let sealed = done && !paths::runtime(layout, &old, &dest);
        if pending(layout, &old, &dest, sealed)? {
            moves.push((old, dest));
        }
    }
    Ok(moves)
}

pub(super) fn transfer(
    layout: &Layout,
    old: &Path,
    dest: &Path,
    backup: &Path,
) -> Result<(), Error> {
    if !pending(layout, old, dest, false)? {
        return Err(conflict(old));
    }
    if paths::usage_cache(layout, old, dest)
        || paths::panel_file(layout, old, dest) && !dest.try_exists()?
    {
        return runtime::cache(layout, old, dest);
    }
    if runtime::pair(layout, old, dest) {
        return runtime::merge(layout, old, dest, backup);
    }
    fs::create_dir_all(parent(dest)?)?;
    journal::record(layout, old, dest)?;
    if !staged(dest) && dest.try_exists()? {
        let displaced = runtime::displaced(layout, dest, backup)?;
        fs::create_dir_all(parent(&displaced)?)?;
        fs::rename(dest, displaced)?;
    }
    if !staged(dest) {
        symlink(dest, dest)?;
    }
    renameat_with(CWD, old, CWD, dest, RenameFlags::EXCHANGE)
        .map_err(|e| Error::Read(old.into(), e.into()))?;
    Ok(())
}

pub(super) fn finish(facts: &Facts, backup: &Path) -> Result<(), Error> {
    let layout = &facts.layout;
    if facts.links_only {
        return Ok(());
    }
    aliases::install(layout, backup)?;
    if complete(&layout.orch)? {
        return Ok(());
    }
    journal::save(&layout.orch.join("setup/journal/complete"), b"1\n")
}
#[cfg(test)]
mod tests;
