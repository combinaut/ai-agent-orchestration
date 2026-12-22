use super::{Error, Layout, Path, check_parent, conflict, fs, journal, paths, symlink};
use rustix::fs::{CWD, RenameFlags, renameat_with};

pub(super) fn pair(layout: &Layout, old: &Path, dest: &Path) -> bool {
    paths::runtime(layout, old, dest) && !dest.is_symlink() && dest.is_file()
}

fn exchange(a: &Path, b: &Path) -> Result<(), Error> {
    renameat_with(CWD, a, CWD, b, RenameFlags::EXCHANGE)
        .map_err(|e| Error::Read(a.into(), e.into()))
}

pub(super) fn merge(layout: &Layout, old: &Path, dest: &Path) -> Result<(), Error> {
    let name = old.file_name().ok_or_else(|| conflict(old))?;
    let dir = layout.orch.join("setup/backups/migration");
    check_parent(layout, &dir.join(name))?;
    fs::create_dir_all(&dir)?;
    let archive = tempfile::Builder::new()
        .prefix("sidebar-")
        .tempdir_in(dir)?;
    let backup = archive.path().join(name);
    symlink(dest, &backup)?;
    journal::alias(layout, old, dest)?;
    if old.metadata()?.modified()? > dest.metadata()?.modified()? {
        exchange(old, dest)?;
    }
    exchange(old, &backup)?;
    let _ = archive.keep();
    Ok(())
}
