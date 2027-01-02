use crate::{
    domain::slots::ProcessId,
    external::{machine::started_ms, watch::native},
};
use rustix::process::getuid;
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone, Default)]
pub(crate) struct Index(Arc<Mutex<Option<Snapshot>>>);

struct Snapshot {
    at: Instant,
    records: Option<HashMap<Uuid, Option<Record>>>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Record {
    pid: u32,
    session_id: Uuid,
    started_at: u64,
    messaging_socket_path: PathBuf,
}

impl Index {
    pub(super) fn find(&self, dir: &Path, id: Uuid, now: Instant) -> Result<Record, ()> {
        let mut cache = self.0.lock().map_err(|_| ())?;
        if cache
            .as_ref()
            .is_none_or(|s| now.duration_since(s.at) >= Duration::from_secs(5))
        {
            *cache = Some(Snapshot {
                at: now,
                records: scan(dir).ok(),
            });
        }
        let records = cache.as_ref().and_then(|s| s.records.as_ref()).ok_or(())?;
        records.get(&id).and_then(Clone::clone).ok_or(())
    }
}

fn scan(dir: &Path) -> io::Result<HashMap<Uuid, Option<Record>>> {
    let mut records = HashMap::new();
    let files = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(records),
        other => other?,
    };
    let mut count = 0;
    for (n, file) in files.enumerate() {
        if n >= 1024 {
            return Err(io::Error::other("too many session entries"));
        }
        let path = file?.path();
        let Some(pid) = filename(&path) else { continue };
        count += 1;
        if count > 256 {
            return Err(io::Error::other("too many session records"));
        }
        if let Ok(Some(record)) = read(&path, pid) {
            records
                .entry(record.session_id)
                .and_modify(|r| *r = None)
                .or_insert(Some(record));
        }
    }
    Ok(records)
}

fn filename(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let pid = name.strip_suffix(".json")?.parse().ok()?;
    (format!("{pid}.json") == name).then_some(pid)
}

fn read(path: &Path, pid: u32) -> io::Result<Option<Record>> {
    let (file, meta) = super::super::reading::open(path, 65536)?;
    if meta.uid() != getuid().as_raw() {
        return Ok(None);
    }
    let mut data = Vec::new();
    file.take(65537).read_to_end(&mut data)?;
    if data.len() as u64 != meta.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let record: Record = serde_json::from_slice(&data)?;
    Ok(
        (record.pid == pid && record.messaging_socket_path.as_os_str().len() <= 104)
            .then_some(record),
    )
}

impl Record {
    pub(super) fn live(&self, dir: &Path) -> Result<bool, ()> {
        let Some(start) = ProcessId::new(self.pid).and_then(started_ms) else {
            return Ok(false);
        };
        let path = dir.join(format!("{}.json", self.pid));
        let current = match read(&path, self.pid) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            other => other.map_err(|_| ())?,
        };
        Ok(self.started_at >= start
            && current.as_ref() == Some(self)
            && native::check_socket(&self.messaging_socket_path, self.pid).is_ok())
    }

    pub(super) fn connect(&self, dir: &Path) -> Option<std::os::unix::net::UnixStream> {
        if !self.live(dir).ok()? {
            return None;
        }
        native::open_socket(&self.messaging_socket_path, self.pid).ok()
    }
}
