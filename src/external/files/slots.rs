use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::PathBuf;

use crate::domain::slots::{Entry, Record, SlotError};

/// The folder that holds one file per slot.
pub(crate) struct SlotFolder {
    dir: PathBuf,
}

impl SlotFolder {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Every readable record, sorted by name. A missing folder has none.
    pub(crate) fn entries(&self) -> Result<Vec<Entry>, SlotError> {
        let unreadable = |error: io::Error| SlotError::Unreadable {
            path: self.dir.clone(),
            problem: error.to_string(),
        };
        let files = match fs::read_dir(&self.dir) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            files => files.map_err(unreadable)?,
        };
        let mut entries = Vec::new();
        for file in files {
            let name = file.map_err(unreadable)?.file_name();
            if !name.as_encoded_bytes().starts_with(b".") {
                entries.extend(self.entry(&name));
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn entry(&self, name: &OsStr) -> Option<Entry> {
        let path = self.dir.join(name);
        let metadata = fs::metadata(&path).ok().filter(fs::Metadata::is_file)?;
        Some(Entry {
            name: name.to_owned(),
            record: Record::parse(&fs::read(&path).ok()?)?,
            modified: metadata.modified().ok()?,
            note: fs::read_to_string(self.dir.join(".notes").join(name))
                .ok()
                .map(|note| note.trim_end().to_owned()),
        })
    }
}
