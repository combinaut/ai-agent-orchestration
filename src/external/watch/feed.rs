use super::{File, OpenOptionsExt, Path, Read, Result, Store, Write, atomic, fs, lock, read};
use std::{
    io::{Seek, SeekFrom},
    os::unix::fs::MetadataExt,
};
const MONITOR: &str = "coordinator-feed.monitor";
const FEED: &str = "coordinator-feed.log";
const MAX: u64 = 1024 * 1024;

pub(crate) fn append(path: &Path, line: &str) -> Result<(u64, u64)> {
    if path.try_exists()? && path.metadata()?.len() + line.len() as u64 + 1 > MAX {
        fs::rename(path, path.with_extension("log.1"))?;
    }
    let mut file = File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    writeln!(file, "{line}")?;
    file.sync_data()?;
    let metadata = file.metadata()?;
    Ok((metadata.ino(), metadata.len()))
}
impl Store {
    pub(crate) fn post(&self, line: &str, fyi: bool) -> Result<(u64, u64)> {
        let _guard = lock(&self.dir, "coordinator-feed")?;
        append(
            &self
                .dir
                .join(if fyi { "coordinator-fyi.log" } else { FEED }),
            line,
        )
    }
    fn record(&self) -> Option<[u64; 5]> {
        read(&self.dir.join(MONITOR), 256)
            .ok()?
            .split_whitespace()
            .map(str::parse)
            .collect::<std::result::Result<Vec<_>, _>>()
            .ok()?
            .try_into()
            .ok()
    }
    pub(crate) fn acknowledged(&self, (ino, end): (u64, u64)) -> bool {
        self.record()
            .is_some_and(|[file, start, offset, previous, _]| {
                (file == ino && start < end && offset >= end) || previous == ino
            })
    }
    pub(crate) fn follow(&self, output: impl Fn(&str) -> Result<()>) -> Result<()> {
        let _lock = lock(&self.dir, "coordinator-feed")?;
        let path = self.dir.join(FEED);
        let file = File::options()
            .read(true)
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&path)?;
        let metadata = file.metadata()?;
        let pid = monitor_pid();
        let initial = [metadata.ino(), metadata.len(), metadata.len(), 0, pid];
        let mut cursor = self.record().filter(|v| v[4] == pid).unwrap_or(initial);
        if cursor[0] != metadata.ino() {
            let backup = path.with_extension("log.1");
            let prior = if backup.try_exists()? && backup.metadata()?.ino() == cursor[0] {
                consume(File::open(backup)?, cursor[2], &output)?;
                cursor[0]
            } else {
                0
            };
            cursor = [metadata.ino(), 0, 0, prior, pid];
        }
        if cursor[2] > metadata.len() {
            cursor[1] = 0;
            cursor[2] = 0;
        }
        cursor[2] = consume(file, cursor[2], &output)?;
        let [ino, start, end, previous, _] = cursor;
        atomic(
            &self.dir.join(MONITOR),
            format!("{ino} {start} {end} {previous} {pid}\n").as_bytes(),
        )
    }
}
fn monitor_pid() -> u64 {
    std::env::var("ORCH_WATCH_PID")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(u64::from(std::process::id()))
}
fn consume(mut file: File, offset: u64, output: &impl Fn(&str) -> Result<()>) -> Result<u64> {
    file.seek(SeekFrom::Start(offset))?;
    let mut data = String::new();
    file.take(MAX).read_to_string(&mut data)?;
    let mut end = offset;
    for line in data.split_inclusive('\n').filter(|l| l.ends_with('\n')) {
        output(line.trim_end())?;
        end += line.len() as u64;
    }
    Ok(end)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gap_does_not_acknowledge_a_missing_rotation() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        db.follow(|_| Ok(())).unwrap();
        let first = db.post("first", false).unwrap();
        let data = "x".repeat(700_000);
        db.post(&data, false).unwrap();
        db.post(&data, false).unwrap();
        db.post(&data, false).unwrap();
        db.follow(|_| Ok(())).unwrap();
        assert!(!db.acknowledged(first));
    }
}
