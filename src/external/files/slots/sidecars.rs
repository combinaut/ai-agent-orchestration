use rustix::fs::OFlags;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::SlotFolder;
use super::regular_file::read_regular;
use crate::domain::slots::{Note, PidField, ProcessId, SlotName};

/// The start time `take` saved for a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SavedStart {
    pub(crate) pid: PidField,
    pub(crate) start: String,
}

impl std::str::FromStr for SavedStart {
    type Err = ();
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut words = text.split_whitespace();
        Ok(Self {
            pid: words.next().ok_or(())?.into(),
            start: words.next().ok_or(())?.to_owned(),
        })
    }
}

fn read_sidecar(path: &Path) -> Option<String> {
    let (bytes, _) = read_regular(path, 256, OFlags::NOFOLLOW).ok()?;
    String::from_utf8(bytes).ok()
}

fn save(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = path.with_file_name(format!(".pending.{}", std::process::id()));
    fs::write(&draft, text)?;
    fs::rename(draft, path)
}

impl SlotFolder {
    pub(crate) fn read_note(&self, name: &OsStr) -> Option<String> {
        let note = read_sidecar(&self.note(name))?;
        let text = note.trim_end();
        (!text.is_empty()).then(|| text.to_owned())
    }

    pub(super) fn note(&self, name: &OsStr) -> PathBuf {
        self.dir.join(".notes").join(name)
    }

    pub(super) fn start(&self, name: &OsStr) -> PathBuf {
        self.dir.join(".ids").join(name)
    }

    pub(crate) fn save_note(&self, name: &SlotName, note: &Note) {
        // A job runs without its note when the note cannot be saved.
        let _ = save(&self.note(name.as_ref()), &format!("{note}\n"));
    }

    pub(crate) fn save_start(&self, name: &SlotName, pid: ProcessId, start: &str) -> bool {
        save(&self.start(name.as_ref()), &format!("{pid} {start}\n")).is_ok()
    }

    pub(crate) fn saved_start(&self, name: &SlotName) -> Option<SavedStart> {
        read_sidecar(&self.start(name.as_ref()))?.parse().ok()
    }
}
