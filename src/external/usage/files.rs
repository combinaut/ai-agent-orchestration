use super::{Samples, usage};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs::{self, DirEntry, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(super) const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SAMPLES: usize = 256;
const SAMPLE_BYTES: u64 = MAX_BYTES / MAX_SAMPLES as u64;
const HEADER_BYTES: u64 = 8 * 1024;

pub(super) fn bounded_json(path: &Path, limit: u64) -> Option<Value> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > limit {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn line_end(byte: u8) -> bool {
    matches!(byte, b'\r' | b'\n')
}

pub(super) fn ledger(root: &Path) -> io::Result<Vec<u8>> {
    let mut file = File::open(root.join("coordinator/usage-ledger.tsv"))?;
    let size = file.metadata()?.len();
    if size <= MAX_BYTES {
        let mut bytes = Vec::new();
        file.take(size).read_to_end(&mut bytes)?;
        return Ok(bytes);
    }

    let mut header = Vec::new();
    (&mut file).take(HEADER_BYTES).read_to_end(&mut header)?;
    let end =
        header.iter().copied().position(line_end).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "ledger header exceeds 8 KiB")
        })?;
    header.truncate(end + 1);

    let budget = MAX_BYTES - HEADER_BYTES;
    file.seek(SeekFrom::Start(size - budget))?;
    let mut tail = Vec::new();
    file.take(budget).read_to_end(&mut tail)?;
    if let Some(end) = tail.iter().copied().position(line_end) {
        header.extend_from_slice(&tail[end + 1..]);
    }
    Ok(header)
}

fn fresh(entry: &DirEntry, time: f64) -> Option<(SystemTime, PathBuf)> {
    if !entry.file_name().as_encoded_bytes().ends_with(b".usage") {
        return None;
    }
    let path = entry.path();
    let metadata = fs::metadata(&path).ok()?;
    let modified = metadata.modified().ok()?;
    let stamp = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs_f64();
    (metadata.is_file() && (0.0..=usage::FRESH).contains(&(time - stamp)))
        .then_some((modified, path))
}

pub(super) fn samples(root: &Path, time: f64, stop: &dyn Fn() -> bool) -> Samples {
    let mut newest = BTreeSet::new();
    let entries = fs::read_dir(root.join("context-usage"));
    for sample in entries
        .into_iter()
        .flatten()
        .flatten()
        .take_while(|_| !stop())
        .filter_map(|e| fresh(&e, time))
    {
        newest.insert(sample);
        if newest.len() > MAX_SAMPLES {
            newest.pop_first();
        }
    }
    let mut samples = Samples::default();
    for (modified, path) in newest.into_iter().take_while(|_| !stop()) {
        if let Some(data) = bounded_json(&path, SAMPLE_BYTES) {
            let stamp = modified
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default();
            samples.record(&data, stamp.as_secs_f64(), time);
        }
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::{MAX_BYTES, MAX_SAMPLES, SAMPLE_BYTES, ledger, samples, usage};
    use jiff::tz::TimeZone;
    use std::{
        fs,
        io::{Seek, SeekFrom, Write},
        time::{Duration, SystemTime},
    };

    #[test]
    fn oversized_ledger_keeps_header_and_complete_recent_rows() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("coordinator");
        fs::create_dir(&dir).unwrap();
        let mut file = fs::File::create(dir.join("usage-ledger.tsv")).unwrap();
        file.write_all(b"session_id\tworkspace_label\tcost_usd\nold\told\t5\n")
            .unwrap();
        file.seek(SeekFrom::Start(MAX_BYTES + 32)).unwrap();
        file.write_all(b"partial\tignored\t99\nnew\trecent\t3\n")
            .unwrap();
        drop(file);
        let bytes = ledger(home.path()).unwrap();
        assert_eq!(
            usage::ledger(&String::from_utf8_lossy(&bytes)),
            "recent: 1 session $3.00"
        );
    }

    #[test]
    fn only_newest_fresh_samples_within_byte_limit_are_read() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("context-usage");
        fs::create_dir(&dir).unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(10_000);
        let old = dir.join("old.usage");
        let content = r#"{"seven_day_pct": 99}"#;
        fs::write(&old, content).unwrap();
        fs::File::open(old)
            .unwrap()
            .set_modified(at - Duration::from_secs(1))
            .unwrap();
        for i in 0..MAX_SAMPLES - 2 {
            let file = fs::File::create(dir.join(format!("{i}.usage"))).unwrap();
            file.set_modified(at).unwrap();
        }
        let mut big = fs::File::create(dir.join("big.usage")).unwrap();
        big.write_all(content.as_bytes()).unwrap();
        big.seek(SeekFrom::Start(SAMPLE_BYTES)).unwrap();
        big.write_all(b" ").unwrap();
        big.set_modified(at).unwrap();
        let good = dir.join("valid.usage");
        fs::write(&good, r#"{"seven_day_pct": 42}"#).unwrap();
        fs::File::open(good).unwrap().set_modified(at).unwrap();
        assert_eq!(
            samples(home.path(), 10_000., &|| false).weekly(10_000., TimeZone::UTC),
            "weekly: 42% (reading 0m old)"
        );
    }
}
