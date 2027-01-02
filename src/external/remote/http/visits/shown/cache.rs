#[cfg(test)]
mod tests;
use super::{Duration, MIB, SystemTime};
use crate::external::remote::folder::Folder;
use std::{fs, io, path::Path};

const COUNT: usize = 256;
const BYTES: u64 = 64 * MIB;
const KEEP_FREE: u64 = 2048 * MIB;
const WEEK: Duration = Duration::from_hours(168);

fn enough(free: u64, size: u64) -> bool {
    free >= KEEP_FREE + size
}

pub(super) fn trim(dir: &Path, now: SystemTime, extra: usize, bytes: u64) -> io::Result<()> {
    let mut entries = Vec::new();
    let mut total = bytes;
    for entry in fs::read_dir(dir)?.take(COUNT * 2 + 1) {
        let entry = entry?;
        let path = entry.path();
        let meta = entry.metadata()?;
        if !meta.is_file() {
            continue;
        }
        let used = meta.modified()?;
        if now.duration_since(used).unwrap_or_default() >= WEEK
            || path.extension().is_some_and(|s| s == "tmp")
        {
            fs::remove_file(path)?;
            continue;
        }
        total = total.saturating_add(meta.len());
        entries.push((used, path, meta.len()));
    }
    if entries.len() > COUNT * 2 {
        return Err(io::Error::other("cache full"));
    }
    entries.sort_unstable();
    let mut count = entries.len() + extra;
    for (_, path, size) in entries {
        if count <= COUNT && total <= BYTES {
            break;
        }
        fs::remove_file(path)?;
        count -= 1;
        total -= size;
    }
    Ok(())
}

fn name(key: &str, large: bool) -> String {
    format!("{key}-{large}.jpg")
}

pub(super) fn get(dir: &Folder, key: &str, large: bool, limit: u64) -> Option<Vec<u8>> {
    trim(&dir.path(""), SystemTime::now(), 0, 0).ok()?;
    let name = name(key, large);
    let bytes = dir.read(&name, limit).ok()??;
    let _ = dir
        .open_or_create(&name)
        .and_then(|f| f.set_modified(SystemTime::now()));
    jpeg(&bytes).then_some(bytes)
}

pub(super) fn jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[255, 216, 255]) && bytes.ends_with(&[255, 217])
}

pub(super) fn save(dir: &Folder, key: &str, large: bool, data: &[u8]) -> io::Result<()> {
    let path = dir.path("");
    let stat = rustix::fs::statvfs(&path)?;
    let bytes = data.len() as u64;
    if enough(stat.f_bavail.saturating_mul(stat.f_frsize), bytes) {
        trim(&path, SystemTime::now(), 1, bytes)?;
        dir.replace(&name(key, large), data)?;
    }
    Ok(())
}
