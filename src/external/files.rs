use crate::domain::reviews::{Error, Result};
use std::fs::{File, TryLockError};
use std::io::Read;
use std::path::Path;

pub(crate) struct FileLock(File);

impl FileLock {
    pub(crate) fn try_acquire(file: File) -> std::result::Result<Self, TryLockError> {
        file.try_lock()?;
        Ok(Self(file))
    }

    #[cfg(test)]
    pub(crate) fn duplicate(&self) -> File {
        self.0.try_clone().unwrap()
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // Forked children can hold a copy of the file descriptor until exec.
        let _ = self.0.unlock();
    }
}

pub(crate) fn read_json(path: &Path, limit: u64) -> Option<serde_json::Value> {
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit)
        .then(|| serde_json::from_slice(&bytes).ok())
        .flatten()
}

pub(crate) fn record(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => Error::NoRecord,
        _ => Error::from(error),
    })
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}
pub(crate) mod slot_settings;
mod slots;

pub(crate) use slots::{FolderLock, LockAttempt, Occupant, SavedStart, SlotFolder};
