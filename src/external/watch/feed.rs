use super::{File, OpenOptionsExt, Path, Read, Result, Store, Write, atomic, fs, lock, read};
use std::{
    io::{Seek, SeekFrom},
    os::unix::fs::MetadataExt,
};
const MONITOR: &str = "coordinator-feed.monitor";
const FEED: &str = "coordinator-feed.log";
const MAX: u64 = 1024 * 1024;

// Each pair maps a live inode to its feed generation.
type Generations = [(u64, u64); 2];

fn generation(path: &Path, inode: u64) -> Result<u64> {
    let state = path.with_extension("generations");
    if !path.ends_with(FEED) || !state.try_exists()? {
        return Ok(inode);
    }
    let entries: Generations = serde_json::from_str(&read(&state, 128)?)?;
    Ok(entries
        .into_iter()
        .find_map(|(file, id)| (file == inode).then_some(id))
        .unwrap_or(inode))
}

fn rotate(path: &Path) -> Result<()> {
    let backup = path.with_extension("log.1");
    if !path.ends_with(FEED) {
        return Ok(fs::rename(path, backup)?);
    }
    let inode = path.metadata()?.ino();
    let id = generation(path, inode)?;
    let next = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    let next_inode = next.as_file().metadata()?.ino();
    let entries = [(inode, id), (next_inode, id.wrapping_add(1).max(1))];
    atomic(
        &path.with_extension("generations"),
        &serde_json::to_vec(&entries)?,
    )?;
    fs::rename(path, backup)?;
    next.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub(crate) fn append(path: &Path, line: &str) -> Result<(u64, u64)> {
    if path.try_exists()? && path.metadata()?.len() + line.len() as u64 + 1 > MAX {
        rotate(path)?;
    }
    let mut file = File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    let id = generation(path, file.metadata()?.ino())?;
    writeln!(file, "{line}")?;
    file.sync_data()?;
    Ok((id, file.metadata()?.len()))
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
    pub(crate) fn acknowledged(&self, (id, end): (u64, u64)) -> bool {
        self.record()
            .is_some_and(|[file, start, offset, previous, _]| {
                (file == id && start < end && offset >= end) || previous == id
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
        let id = generation(&path, metadata.ino())?;
        let initial = [id, metadata.len(), metadata.len(), 0, pid];
        let mut cursor = self.record().filter(|v| v[4] == pid).unwrap_or(initial);
        if cursor[0] != id {
            let prior = consume_backup(&path, cursor[0], cursor[2], &output)?;
            cursor = [id, 0, 0, prior, pid];
        }
        if cursor[2] > metadata.len() {
            cursor[1] = 0;
            cursor[2] = 0;
        }
        cursor[2] = consume(file, cursor[2], &output)?;
        let [current, start, end, previous, _] = cursor;
        atomic(
            &self.dir.join(MONITOR),
            format!("{current} {start} {end} {previous} {pid}\n").as_bytes(),
        )
    }
}
fn consume_backup(
    path: &Path,
    id: u64,
    offset: u64,
    output: &impl Fn(&str) -> Result<()>,
) -> Result<u64> {
    let backup = path.with_extension("log.1");
    if !backup.try_exists()? || generation(path, backup.metadata()?.ino())? != id {
        return Ok(0);
    }
    consume(File::open(backup)?, offset, output)?;
    Ok(id)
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
        let skipped = db.post(&data, false).unwrap();
        let current = db.post(&data, false).unwrap();
        db.follow(|_| Ok(())).unwrap();
        assert!(!db.acknowledged(first));
        assert!(!db.acknowledged(skipped));
        assert!(db.acknowledged(current));
    }

    #[test]
    fn each_rotation_drains_the_unread_tail_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path()).unwrap();
        db.follow(|_| Ok(())).unwrap();
        let data = "x".repeat(700_000);
        db.post(&data, false).unwrap();
        db.follow(|_| Ok(())).unwrap();
        for _ in 0..4 {
            let tail = db.post("tail", false).unwrap();
            let current = db.post(&data, false).unwrap();
            let reader = Store::open(dir.path()).unwrap();
            let lines = std::cell::RefCell::new(Vec::new());
            reader
                .follow(|line| {
                    lines.borrow_mut().push(line.len());
                    Ok(())
                })
                .unwrap();
            assert_eq!(lines.into_inner(), [4, data.len()]);
            assert!(reader.acknowledged(tail));
            assert!(reader.acknowledged(current));
        }
    }
}
