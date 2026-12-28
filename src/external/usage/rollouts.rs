use crate::domain::usage::{FRESH, Rollouts};
use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use rusqlite::{Connection, OpenFlags};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

fn indexed(home: &Path, cutoff: f64) -> rusqlite::Result<Vec<PathBuf>> {
    let mut db = Connection::open_with_flags(
        home.join("state_5.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    db.busy_timeout(Duration::from_millis(100))?;
    db.progress_handler(1_000_000, Some(|| true))?;
    let mut query=db.prepare("SELECT rollout_path FROM threads WHERE archived = 0 AND updated_at >= ? ORDER BY updated_at DESC LIMIT 48")?;
    query
        .query_map([cutoff], |r| r.get::<_, String>(0).map(PathBuf::from))?
        .collect()
}

fn dates(now: f64) -> BTreeSet<String> {
    [now, now - FRESH]
        .into_iter()
        .filter_map(|t| Timestamp::from_duration(SignedDuration::try_from_secs_f64(t).ok()?).ok())
        .flat_map(|t| {
            [TimeZone::UTC, TimeZone::system()]
                .map(|tz| tz.to_datetime(t).strftime("%Y/%m/%d").to_string())
        })
        .collect()
}

fn files(day: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(day)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let s = name.as_encoded_bytes();
            s.starts_with(b"rollout-") && s.ends_with(b".jsonl")
        })
        .map(|e| e.path())
}

fn candidate(path: &Path, root: &Path, cutoff: f64) -> Option<(SystemTime, PathBuf)> {
    let path = path.canonicalize().ok()?;
    if !path.starts_with(root) || !path.is_file() {
        return None;
    }
    let at = path.metadata().ok()?.modified().ok()?;
    (at.duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs_f64()
        >= cutoff)
        .then_some((at, path))
}

fn tail(path: &Path) -> Option<Vec<u8>> {
    const SIZE: u64 = 256 * 1024;
    let mut file = fs::File::open(path).ok()?;
    let start = file.metadata().ok()?.len().saturating_sub(SIZE);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(SIZE).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn record(output: &mut Rollouts, path: &Path, now: f64) {
    let Some(bytes) = tail(path) else { return };
    for row in bytes.rsplit(|b| *b == b'\n') {
        if row.windows(13).any(|s| s == b"\"rate_limits\"") {
            output.record(row, now);
        }
    }
}

pub(super) fn recent(home: &Path, now: f64, stop: &dyn Fn() -> bool) -> Rollouts {
    let mut output = Rollouts::default();
    let Ok(root) = home.join("sessions").canonicalize() else {
        return output;
    };
    let days = dates(now);
    let paths = indexed(home, now - FRESH)
        .unwrap_or_default()
        .into_iter()
        .chain(days.iter().flat_map(|d| files(&root.join(d))));
    let mut newest = BTreeSet::new();
    for path in paths
        .take_while(|_| !stop())
        .filter_map(|p| candidate(&p, &root, now - FRESH))
    {
        newest.insert(path);
        if newest.len() > 48 {
            newest.pop_first();
        }
    }
    for (_, path) in newest.iter().rev().take_while(|_| !stop()) {
        record(&mut output, path, now);
    }
    output
}
