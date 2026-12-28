use super::{Error, Layout, Path, conflict, fs, journal, list};
use crate::external::setup::is_endpoint;
use std::collections::BTreeSet;

fn copy(
    dir: &Path,
    target: &Path,
    skipped: &mut BTreeSet<String>,
    cursors: bool,
) -> Result<(), Error> {
    if dir.is_symlink() || target.is_symlink() {
        return Err(conflict(dir));
    }
    for file in list(dir)? {
        let name = file.file_name().ok_or_else(|| conflict(&file))?;
        let dest = target.join(name);
        if file.is_symlink() || dest.is_symlink() {
            return Err(conflict(&file));
        }
        if file.is_dir() {
            copy(&file, &dest, skipped, cursors)?;
        } else if file.extension().is_some_and(|s| s == "cursor") == cursors {
            import(&file, &dest, skipped, cursors)?;
        }
    }
    Ok(())
}
fn import(
    file: &Path,
    dest: &Path,
    skipped: &mut BTreeSet<String>,
    cursor: bool,
) -> Result<(), Error> {
    if is_endpoint(&file.symlink_metadata()?) {
        return Ok(());
    }
    if !file.is_file() {
        return Err(conflict(file));
    }
    if dest.try_exists()? {
        if file.extension().is_some_and(|s| s == "json")
            && !is_endpoint(&dest.symlink_metadata()?)
            && fs::read(file)? != fs::read(dest)?
            && let Some(stem) = file.file_stem()
        {
            skipped.insert(format!("\"{}\"", stem.to_string_lossy()));
        }
        return Ok(());
    }
    let bytes = fs::read(file)?;
    if cursor
        && skipped
            .iter()
            .any(|s| String::from_utf8_lossy(&bytes).contains(s))
    {
        return Ok(());
    }
    journal::save(dest, &bytes)
}

pub(in crate::external::setup) fn migrate(layout: &Layout) -> Result<(), Error> {
    let coord = layout.claude().join("coordinator");
    let marker = coord.join("watchers/.migration-state-copied");
    if marker.try_exists()? || !coord.join("v2").is_dir() {
        return Ok(());
    }
    for (source, target) in [("bindings", "bindings"), ("prod-context", "watchers")] {
        let old = coord.join("v2").join(source);
        let dest = layout.orch.join("state").join(target);
        let mut skipped = BTreeSet::new();
        copy(&old, &dest, &mut skipped, false)?;
        copy(&old, &dest, &mut skipped, true)?;
    }
    journal::save(&marker, b"")
}
