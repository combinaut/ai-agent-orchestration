use super::{
    Error, Facts, Layout, Path, PathBuf, check_parent, conflict, fs, journal, managed, monitor,
    paths, pause, staged,
};
use rustix::fs::{CWD, RenameFlags, renameat_with};

pub(super) fn check(layout: &Layout) -> Result<(), Error> {
    if layout.orch.join("setup/journal/undo").try_exists()?
        || layout.orch.join("setup/undo-restart").try_exists()?
    {
        return Err(Error::Refused(
            "Undo in progress. Run orch setup undo.".into(),
        ));
    }
    Ok(())
}

pub(in crate::external::setup) fn reverse(facts: &Facts) -> Result<(), Error> {
    let layout = &facts.layout;
    let dir = layout.orch.join("setup/journal");
    let pending = layout.orch.join("setup/undo-restart");
    if dir.try_exists()? {
        if pending.try_exists()? {
            return Err(conflict(&pending));
        }
        fence(&dir)?;
        let result = pause::stop(facts).and_then(|()| restore(layout));
        let resumed = monitor::resume(layout);
        result?;
        resumed?;
        fs::rename(&dir, &pending)?;
    }
    if pending.try_exists()? {
        pause::restart(facts, &pending.join("services"))?;
        let archive = tempfile::Builder::new()
            .prefix("undone-")
            .tempdir_in(layout.orch.join("setup"))?;
        fs::rename(&pending, archive.path().join("journal"))?;
        archive.close()?;
    }
    Ok(())
}

fn fence(dir: &Path) -> Result<(), Error> {
    let marker = dir.join("undo");
    if !marker.try_exists()? {
        journal::save(&marker, b"1")?;
    }
    let complete = dir.join("complete");
    if complete.try_exists()? {
        fs::remove_file(complete)?;
    }
    Ok(())
}

fn restore(layout: &Layout) -> Result<(), Error> {
    let pairs = paths::candidates(layout)?;
    let mut recorded = vec![];
    for (old, dest) in pairs {
        if journal::recorded(layout, &old)? {
            validate_pair(layout, &old, &dest)?;
            recorded.push((old, dest));
        }
    }
    managed::restore(layout)?;
    super::checks::restored(layout)?;
    let kept = existing(layout)?;
    for (old, dest) in recorded.iter().rev() {
        revert(old, dest, kept.contains(dest))?;
    }
    for (old, dest) in recorded {
        if old.is_symlink() || dest.is_symlink() || !kept.contains(&dest) && dest.try_exists()? {
            return Err(conflict(&old));
        }
    }
    Ok(())
}

fn validate_pair(layout: &Layout, old: &Path, dest: &Path) -> Result<(), Error> {
    check_parent(layout, dest)?;
    let entry = journal::path(layout, old)?;
    if entry.is_symlink() {
        return Err(conflict(&entry));
    }
    let data: serde_json::Value =
        serde_json::from_slice(&fs::read(&entry)?).map_err(|_| conflict(&entry))?;
    if data["from"] != serde_json::json!(old) || data["to"] != serde_json::json!(dest) {
        return Err(conflict(&entry));
    }
    if old.is_symlink() && fs::read_link(old)? != dest || dest.is_symlink() && !staged(dest) {
        return Err(conflict(old));
    }
    if old.is_symlink() && staged(dest)
        || !old.is_symlink() && !staged(dest) && old.try_exists()? && dest.try_exists()?
    {
        return Err(conflict(dest));
    }
    Ok(())
}

fn revert(old: &Path, dest: &Path, keep: bool) -> Result<(), Error> {
    if old.is_symlink() {
        if fs::read_link(old)? != dest {
            return Err(conflict(old));
        }
        if keep || !dest.try_exists()? {
            fs::remove_file(old)?;
            return Ok(());
        }
        renameat_with(CWD, old, CWD, dest, RenameFlags::EXCHANGE).map_err(std::io::Error::from)?;
    } else if !keep && !staged(dest) && dest.try_exists()? {
        renameat_with(CWD, dest, CWD, old, RenameFlags::NOREPLACE).map_err(std::io::Error::from)?;
    }
    if staged(dest) {
        fs::remove_file(dest)?;
    }
    Ok(())
}

fn existing(layout: &Layout) -> Result<Vec<PathBuf>, Error> {
    let saved = layout.orch.join("setup/journal/existing");
    if !saved.try_exists()? {
        return Ok(vec![]);
    }
    serde_json::from_slice(&fs::read(&saved)?).map_err(|_| conflict(&saved))
}

pub(super) fn remember(layout: &Layout) -> Result<(), Error> {
    let saved = layout.orch.join("setup/journal/existing");
    if saved.try_exists()? {
        return Ok(());
    }
    let mut keep = vec![];
    for (old, dest) in paths::candidates(layout)? {
        if !journal::recorded(layout, &old)? && !dest.is_symlink() && dest.try_exists()? {
            keep.push(dest);
        }
    }
    journal::save(&saved, serde_json::json!(keep).to_string().as_bytes())
}

#[cfg(test)]
mod tests;
