use rustix::fs::{CWD, OFlags, RenameFlags, renameat_with};
use rustix::io::Errno;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::time::SystemTime;

use super::lock_owner::FolderLock;
use super::regular_file::read_regular;
use super::{SlotFolder, same_file, unsupported};
use crate::domain::slots::{Entry, ProcessId, Record, SlotError, SlotFile, SlotName};

/// Who holds a slot name.
#[derive(Debug)]
pub(crate) enum Occupant {
    Nobody,
    Slot(Entry),
    DanglingLink,
    Unknown,
}

impl Occupant {
    pub(crate) fn record(&self) -> Option<&Record> {
        match self {
            Self::Slot(Entry::Readable { record, .. }) => Some(record),
            _ => None,
        }
    }

    pub(crate) fn pid(&self) -> Option<ProcessId> {
        self.record()?.pid
    }
}

fn unreadable_modified(path: &Path, error: ErrorKind) -> Option<SystemTime> {
    if matches!(error, ErrorKind::NotFound | ErrorKind::InvalidData) {
        return None;
    }
    path.metadata()
        .ok()
        .filter(fs::Metadata::is_file)?
        .modified()
        .ok()
}

fn publish_pid(
    lock: &FolderLock,
    pid: ProcessId,
    draft: &Path,
    slot: &Path,
) -> std::io::Result<Option<File>> {
    let mut file = File::create_new(draft)?;
    writeln!(file, "{pid}")?;
    if !lock.held() {
        return Ok(None);
    }
    renameat_with(CWD, draft, CWD, slot, RenameFlags::NOREPLACE)?;
    Ok(Some(file))
}

impl SlotFolder {
    fn entry(&self, name: &OsStr) -> Option<SlotFile> {
        let path = self.dir.join(name);
        let (entry, modified) = match read_regular(&path, 64 * 1024, OFlags::empty()) {
            Ok((bytes, time)) => {
                let record = Record::try_from(bytes.as_slice()).ok()?;
                (
                    Entry::Readable {
                        record,
                        is_link: path.is_symlink(),
                    },
                    time,
                )
            }
            Err(error) => (Entry::Unreadable, unreadable_modified(&path, error.kind())?),
        };
        Some(SlotFile {
            name: name.to_owned(),
            entry,
            modified,
        })
    }

    pub(crate) fn entries(&self) -> Result<Vec<SlotFile>, SlotError> {
        let files = match fs::read_dir(&self.dir) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            files => files.map_err(|error| self.cannot_read(&error))?,
        };
        let mut entries = files
            .filter_map(|file| self.visible_entry(file).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn visible_entry(
        &self,
        file: std::io::Result<fs::DirEntry>,
    ) -> Result<Option<SlotFile>, SlotError> {
        let name = file.map_err(|error| self.cannot_read(&error))?.file_name();
        if name.as_encoded_bytes().starts_with(b".") {
            return Ok(None);
        }
        Ok(self
            .entry(&name)
            .filter(|file| matches!(file.entry, Entry::Readable { .. })))
    }

    pub(crate) fn occupant(&self, name: &SlotName) -> Occupant {
        let path = self.dir.join(name.as_ref() as &OsStr);
        if let Some(entry) = self.entry(name.as_ref()) {
            Occupant::Slot(entry.entry)
        } else if path.exists() {
            Occupant::Unknown
        } else if path.is_symlink() {
            Occupant::DanglingLink
        } else {
            Occupant::Nobody
        }
    }

    pub(crate) fn remove(&self, name: &OsStr) -> Result<(), SlotError> {
        for path in [self.note(name), self.start(name), self.dir.join(name)] {
            if let Err(error) = fs::remove_file(path)
                && error.kind() != ErrorKind::NotFound
            {
                return Err(self.cannot_write());
            }
        }
        Ok(())
    }

    pub(crate) fn publish(
        &self,
        lock: &FolderLock,
        name: &SlotName,
        pid: ProcessId,
    ) -> Result<Option<File>, SlotError> {
        let draft = self.dir.join(format!(".slot.{}", self.own_id));
        let slot = self.dir.join(name.as_ref() as &OsStr);
        let result = publish_pid(lock, pid, &draft, &slot);
        if !matches!(result, Ok(Some(_))) {
            let _ = fs::remove_file(draft);
        }
        #[cfg(test)]
        if matches!(result, Ok(Some(_)))
            && let Some(after_publish) = self.after_publish
        {
            after_publish(&self.dir);
        }
        result.map_err(|error| {
            if Errno::from_io_error(&error).is_some_and(unsupported) {
                SlotError::UnsupportedRename(self.dir.clone())
            } else {
                SlotError::CannotPublish(slot)
            }
        })
    }

    pub(crate) fn owns(&self, name: &SlotName, pid: ProcessId, file: &File) -> bool {
        same_file(file, &self.dir.join(name.as_ref() as &OsStr))
            && self.occupant(name).pid() == Some(pid)
    }
}

#[cfg(test)]
mod tests;
