use crate::domain::reviews::{Error, Result};
use std::path::Path;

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
