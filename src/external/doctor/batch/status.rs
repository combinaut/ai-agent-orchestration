use super::{folder, fs, io};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    io::{Read, Seek, Write},
    path::Path,
};

pub(super) const KEY: &str = "ORCH_DOCTOR_STATUS";
const PREFIX: &str = "updates.status-";

#[derive(Serialize, Deserialize)]
pub(crate) struct Record {
    pub(crate) index: usize,
    pub(crate) event: Event,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Event {
    Started,
    Pruned { count: usize },
    Completed,
    Failed { reason: String },
}

pub(crate) struct Status(tempfile::NamedTempFile);

impl Status {
    pub(super) fn new(dir: &Path) -> io::Result<Self> {
        super::ensure_dir(dir)?;
        tempfile::Builder::new()
            .prefix(PREFIX)
            .tempfile_in(dir)
            .map(Self)
    }
    pub(super) fn name(&self) -> &OsStr {
        self.0.path().file_name().unwrap_or_default()
    }
    pub(crate) fn read(&mut self) -> io::Result<Vec<Record>> {
        let file = self.0.as_file_mut();
        let start = file.stream_position()?;
        let mut bytes = Vec::new();
        file.take(4 * 1024 * 1024).read_to_end(&mut bytes)?;
        let complete = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        file.seek(std::io::SeekFrom::Start(start + complete as u64))?;
        Ok(bytes[..complete]
            .split_inclusive(|b| *b == b'\n')
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect())
    }
}

pub(super) fn writer() -> io::Result<fs::File> {
    let dir = folder();
    if let Some(name) = std::env::var_os(KEY) {
        let path = Path::new(&name);
        if path.file_name() != Some(&name) || !name.to_string_lossy().starts_with(PREFIX) {
            return Err(io::Error::other("Invalid status file"));
        }
        return fs::OpenOptions::new().append(true).open(dir.join(path));
    }
    super::ensure_dir(&dir)?;
    tempfile::NamedTempFile::new_in(&dir)?
        .persist(dir.join("updates.status"))
        .map_err(|e| e.error)
}

pub(super) fn write(file: &mut fs::File, index: usize, event: Event) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(&Record { index, event })?;
    bytes.push(b'\n');
    file.write_all(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_status_ignores_incomplete_records() {
        let dir = tempfile::tempdir().unwrap();
        let mut old = Status::new(dir.path()).unwrap();
        write(old.0.as_file_mut(), 0, Event::Completed).unwrap();
        let mut current = Status::new(dir.path()).unwrap();
        assert!(current.read().unwrap().is_empty());
        let mut writer = current.0.reopen().unwrap();
        writer
            .write_all(br#"{"index":1,"event":"started"}"#)
            .unwrap();
        assert!(current.read().unwrap().is_empty());
        writer.write_all(b"\n").unwrap();
        let records = current.read().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].index, 1);
    }
}
