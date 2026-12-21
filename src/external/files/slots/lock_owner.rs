use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use super::super::FileLock;
use super::same_file;
use crate::domain::slots::PidField;

/// The `.lock` folder, held by this process.
pub(crate) struct FolderLock {
    pub(super) path: PathBuf,
    pub(super) owner: LockOwner,
    pub(super) directory: File,
    pub(super) _exclusive: FileLock,
}

#[derive(PartialEq, Eq)]
pub(super) struct LockOwner {
    pub(super) pid: PidField,
    pub(super) started: String,
}

impl LockOwner {
    pub(super) fn stage(&self, draft: &Path) -> std::io::Result<File> {
        fs::create_dir(draft)?;
        fs::write(draft.join("pid"), format!("{}\n", self.pid))?;
        fs::write(draft.join("started"), format!("{}\n", self.started))?;
        File::open(draft)
    }

    pub(super) fn read(lock: &Path) -> Self {
        let word = |name| {
            let text = fs::read_to_string(lock.join(name)).unwrap_or_default();
            text.trim_end().to_owned()
        };
        Self {
            pid: word("pid").as_str().into(),
            started: word("started"),
        }
    }
}

impl FolderLock {
    pub(crate) fn held(&self) -> bool {
        same_file(&self.directory, &self.path) && LockOwner::read(&self.path) == self.owner
    }
}

impl Drop for FolderLock {
    fn drop(&mut self) {
        if self.held() {
            let _ = clear(&self.path, &self.directory, &self.owner);
        }
    }
}

pub(super) fn clear(lock: &Path, directory: &File, owner: &LockOwner) -> Result<bool, Errno> {
    let displaced = lock.with_file_name(format!(".lock.stale.{}", std::process::id()));
    renameat_with(CWD, lock, CWD, &displaced, RenameFlags::NOREPLACE)?;
    if !same_file(directory, &displaced) || LockOwner::read(&displaced) != *owner {
        let _ = renameat_with(CWD, &displaced, CWD, lock, RenameFlags::NOREPLACE);
        return Ok(false);
    }
    remove_lock(&displaced);
    Ok(true)
}

pub(super) fn remove_lock(path: &Path) {
    for name in ["pid", "started"] {
        let _ = fs::remove_file(path.join(name));
    }
    let _ = fs::remove_dir(path);
}

#[cfg(test)]
mod tests;
