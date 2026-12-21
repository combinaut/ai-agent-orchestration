use super::{Error, Layout, Path, PathBuf, conflict, fs, parent};
use std::{io::Write, os::unix::fs::MetadataExt};
use tempfile::NamedTempFile;

pub(super) fn path(layout: &Layout, old: &Path) -> Result<PathBuf, Error> {
    let rel = old
        .strip_prefix(layout.claude())
        .map_err(|_| conflict(old))?;
    let file = layout.orch.join("setup/journal").join(rel);
    super::check_parent(layout, &file)?;
    Ok(file)
}

pub(super) fn recorded(layout: &Layout, old: &Path) -> Result<bool, Error> {
    Ok(path(layout, old)?.try_exists()?)
}

fn record_data(old: &Path, dest: &Path) -> Result<String, Error> {
    if old.to_str().is_none() || dest.to_str().is_none() {
        return Err(conflict(old));
    }
    let meta = old.symlink_metadata()?;
    Ok(serde_json::json!({"from":old,"to":dest,"uid":meta.uid(),"gid":meta.gid(),"mode":meta.mode(),
        "device":meta.dev(),"inode":meta.ino()}).to_string())
}

pub(super) fn verify(layout: &Layout, old: &Path, dest: &Path) -> Result<(), Error> {
    let entry = path(layout, old)?;
    if entry.is_symlink() || fs::read_to_string(&entry)? != record_data(old, dest)? {
        return Err(conflict(&entry));
    }
    Ok(())
}

pub(super) fn save(path: &Path, body: &[u8]) -> Result<(), Error> {
    let dir = parent(path)?;
    fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(body)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

fn backup_file(source: &Path, dest: &Path) -> Result<(), Error> {
    let dir = parent(dest)?;
    fs::create_dir_all(dir)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    std::io::copy(&mut fs::File::open(source)?, &mut tmp)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(dest).map_err(|e| e.error)?;
    Ok(())
}

pub(super) fn record(layout: &Layout, old: &Path, dest: &Path) -> Result<(), Error> {
    let entry = path(layout, old)?;
    if entry.try_exists()? {
        return verify(layout, old, dest);
    }
    if old.is_file() {
        let backup = layout.orch.join("setup/backups/migration").join(
            old.strip_prefix(layout.claude())
                .map_err(|_| conflict(old))?,
        );
        super::check_parent(layout, &backup)?;
        if backup.is_symlink() {
            return Err(conflict(&backup));
        }
        if !backup.try_exists()? {
            backup_file(old, &backup)?;
        }
    }
    save(&entry, record_data(old, dest)?.as_bytes())
}

pub(super) fn alias(layout: &Layout, old: &Path, dest: &Path) -> Result<(), Error> {
    let entry = path(layout, old)?;
    if !entry.try_exists()? {
        save(
            &entry,
            serde_json::json!({"from":old,"to":dest,"alias":true})
                .to_string()
                .as_bytes(),
        )?;
    }
    Ok(())
}
