use rustix::fs::{CWD, OFlags, RenameFlags, renameat_with};
use rustix::io::Errno;
use std::fs::{self, File, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::lock_owner::{FolderLock, LockOwner, clear, remove_lock};
use super::{SlotFolder, same_file, unsupported};
use crate::domain::slots::{LOCK_MAX_AGE, PidField, Processes, SlotError, lock_is_abandoned};
use crate::external::files::FileLock;

enum NewFolder {
    Created,
    Exists,
    NotAFolder,
}

fn age(path: &Path, now: SystemTime) -> Option<Duration> {
    let modified = fs::metadata(path).and_then(|it| it.modified()).ok()?;
    Some(now.duration_since(modified).unwrap_or_default())
}

pub(crate) enum LockAttempt {
    Acquired(FolderLock),
    Busy,
    NotAFolder(PathBuf),
}

impl SlotFolder {
    fn create(&self, path: &Path) -> Result<NewFolder, SlotError> {
        match fs::create_dir(path) {
            Ok(()) => Ok(NewFolder::Created),
            Err(error) if error.kind() != ErrorKind::AlreadyExists => Err(self.cannot_write()),
            Err(_) if path.is_dir() || path.symlink_metadata().is_err() => Ok(NewFolder::Exists),
            Err(_) => Ok(NewFolder::NotAFolder),
        }
    }

    fn own_lock(
        &self,
        path: PathBuf,
        now: SystemTime,
        exclusive: FileLock,
    ) -> Result<LockAttempt, SlotError> {
        let draft = self.dir.join(".lock.pending");
        remove_lock(&draft);
        let owner = LockOwner {
            pid: PidField::Valid(self.own_id),
            started: now
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
                .to_string(),
        };
        let directory = owner.stage(&draft).map_err(|_| self.cannot_write())?;
        if let Err(error) = renameat_with(CWD, &draft, CWD, &path, RenameFlags::NOREPLACE) {
            remove_lock(&draft);
            return self.rename_failure(error);
        }
        Ok(LockAttempt::Acquired(FolderLock {
            path,
            owner,
            directory,
            _exclusive: exclusive,
        }))
    }

    fn rename_failure(&self, error: rustix::io::Errno) -> Result<LockAttempt, SlotError> {
        if unsupported(error) {
            return Err(SlotError::UnsupportedRename(self.dir.clone()));
        }
        match error {
            Errno::EXIST | Errno::NOTEMPTY | Errno::NOENT => Ok(LockAttempt::Busy),
            _ => Err(self.cannot_write()),
        }
    }

    fn reclaim(
        lock: &Path,
        directory: &File,
        owner: &LockOwner,
        now: SystemTime,
        processes: &impl Processes,
    ) -> Result<bool, Errno> {
        if !same_file(directory, lock) || LockOwner::read(lock) != *owner {
            return Ok(false);
        }
        if !age(lock, now).is_some_and(|age| lock_is_abandoned(&owner.pid, age, processes)) {
            return Ok(false);
        }
        clear(lock, directory, owner)
    }

    pub(crate) fn try_lock(
        &self,
        now: SystemTime,
        processes: &impl Processes,
    ) -> Result<LockAttempt, SlotError> {
        let Some(exclusive) = self.exclusive()? else {
            return Ok(LockAttempt::Busy);
        };
        self.acquire(now, processes, exclusive)
    }

    fn exclusive(&self) -> Result<Option<FileLock>, SlotError> {
        fs::create_dir_all(&self.dir).map_err(|_| self.cannot_write())?;
        let path = self.dir.join(".lock.rust");
        let flags =
            OFlags::RDONLY | OFlags::CREATE | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW;
        let exclusive = rustix::fs::open(path, flags, rustix::fs::Mode::from_raw_mode(0o666))
            .map(File::from)
            .map_err(|_| self.cannot_write())?;
        if !exclusive.metadata().is_ok_and(|m| m.is_file()) {
            return Err(self.cannot_write());
        }
        match FileLock::try_acquire(exclusive) {
            Ok(lock) => Ok(Some(lock)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(_) => Err(self.cannot_write()),
        }
    }

    fn acquire(
        &self,
        now: SystemTime,
        processes: &impl Processes,
        exclusive: FileLock,
    ) -> Result<LockAttempt, SlotError> {
        let lock = self.dir.join(".lock");
        match lock.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return self.own_lock(lock, now, exclusive);
            }
            Ok(m) if !m.is_dir() => return Ok(LockAttempt::NotAFolder(lock)),
            Err(_) => return Err(self.cannot_write()),
            Ok(_) => {}
        }
        let Ok(directory) = File::open(&lock) else {
            return Ok(LockAttempt::Busy);
        };
        let owner = LockOwner::read(&lock);
        let abandoned =
            age(&lock, now).is_some_and(|age| lock_is_abandoned(&owner.pid, age, processes));
        if !abandoned {
            return Ok(LockAttempt::Busy);
        }

        let reclaim = self.dir.join(".lock-reclaim");
        if age(&reclaim, now).is_some_and(|age| age > LOCK_MAX_AGE) {
            let _ = fs::remove_dir(&reclaim);
        }
        match self.create(&reclaim)? {
            NewFolder::Created => {}
            NewFolder::NotAFolder => return Ok(LockAttempt::NotAFolder(reclaim)),
            NewFolder::Exists => return Ok(LockAttempt::Busy),
        }
        let cleared = Self::reclaim(&lock, &directory, &owner, now, processes);
        let _ = fs::remove_dir(&reclaim);
        match cleared {
            Ok(true) => self.own_lock(lock, now, exclusive),
            Ok(false) => Ok(LockAttempt::Busy),
            Err(error) => self.rename_failure(error),
        }
    }
}

#[cfg(test)]
mod tests;
