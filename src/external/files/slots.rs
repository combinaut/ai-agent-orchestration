mod events;
#[cfg(test)]
mod fixture;
mod lock;
mod lock_owner;
mod records;
mod regular_file;
mod sidecars;

pub(crate) use lock::LockAttempt;
pub(crate) use lock_owner::FolderLock;
pub(crate) use records::Occupant;
pub(crate) use sidecars::SavedStart;

use rustix::io::Errno;
use std::fs::{self, File};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::domain::slots::{ProcessId, SlotError};

/// The folder that holds one file per slot, shared with the old heavy-slot.
pub(crate) struct SlotFolder {
    dir: PathBuf,
    own_id: ProcessId,
    #[cfg(test)]
    pub(crate) after_publish: Option<fn(&Path)>,
}

fn same_file(file: &File, path: &Path) -> bool {
    file.metadata()
        .and_then(|original| {
            fs::symlink_metadata(path)
                .map(|now| original.dev() == now.dev() && original.ino() == now.ino())
        })
        .unwrap_or(false)
}

fn unsupported(error: Errno) -> bool {
    [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS, Errno::INVAL].contains(&error)
}

impl SlotFolder {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            own_id: ProcessId::own(),
            #[cfg(test)]
            after_publish: None,
        }
    }

    fn cannot_write(&self) -> SlotError {
        SlotError::CannotWrite(self.dir.clone())
    }

    fn cannot_read(&self, error: &std::io::Error) -> SlotError {
        SlotError::CannotRead {
            path: self.dir.clone(),
            problem: error.to_string(),
        }
    }

    pub(crate) fn exists(&self) -> bool {
        self.dir.try_exists().unwrap_or(true)
    }
}
