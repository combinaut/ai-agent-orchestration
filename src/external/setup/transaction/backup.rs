use super::{Error, Path, apply, fs, io};
use std::os::unix::fs::FileTypeExt;
use walkdir::WalkDir;

pub(in crate::external::setup) fn copy_tree(
    src: &Path,
    dest: &Path,
    live: bool,
) -> Result<(), Error> {
    backup_tree(src, dest, live).map(|_| ())
}

pub(super) fn backup_tree(src: &Path, dest: &Path, live: bool) -> Result<bool, Error> {
    let mut skipped = false;
    fs::create_dir_all(apply::parent(dest)?)?;
    for entry in WalkDir::new(src).follow_root_links(false) {
        let entry = match entry {
            Err(e)
                if live
                    && e.io_error()
                        .is_some_and(|err| err.kind() == io::ErrorKind::NotFound) =>
            {
                continue;
            }
            item => item.map_err(io::Error::other)?,
        };
        let path = entry.path();
        let target = if path == src {
            dest.into()
        } else {
            dest.join(path.strip_prefix(src).map_err(io::Error::other)?)
        };
        match copy_entry(path, &target) {
            Err(e)
                if live
                    && e.kind() == io::ErrorKind::NotFound
                    && !path.is_symlink()
                    && !path.try_exists()? => {}
            result => skipped |= result?,
        }
    }
    Ok(skipped)
}

fn copy_entry(path: &Path, target: &Path) -> io::Result<bool> {
    let meta = path.symlink_metadata()?;
    if meta.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(path)?, target)?;
    } else if meta.is_dir() {
        fs::create_dir(target)?;
        fs::set_permissions(target, meta.permissions())?;
    } else if meta.is_file() {
        fs::copy(path, target)?;
    } else if meta.file_type().is_fifo() || meta.file_type().is_socket() {
        return Ok(true);
    } else {
        return Err(io::Error::other(format!(
            "Cannot back up {}",
            path.display()
        )));
    }
    Ok(false)
}

#[test]
fn backup_skips_vanished_source() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("backup");
    copy_tree(&tmp.path().join("gone"), &dest, true).unwrap();
    assert!(!dest.exists());
}
