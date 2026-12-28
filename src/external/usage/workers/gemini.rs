use super::{HashSet, Path, Reading, Value, database};
use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
use std::fs;

fn fields(mut bytes: &[u8]) -> Option<Vec<(u32, &[u8])>> {
    let mut values = vec![];
    while !bytes.is_empty() {
        let (tag, wire) = decode_key(&mut bytes).ok()?;
        if wire != WireType::LengthDelimited {
            skip_field(wire, tag, &mut bytes, DecodeContext::default()).ok()?;
            continue;
        }
        let size = usize::try_from(decode_varint(&mut bytes).ok()?).ok()?;
        let (value, rest) = bytes.split_at_checked(size)?;
        values.push((tag, value));
        bytes = rest;
    }
    Some(values)
}

fn field(bytes: &[u8], tag: u32) -> Option<&[u8]> {
    fields(bytes)?
        .into_iter()
        .rev()
        .find(|(k, _)| *k == tag)
        .map(|(_, b)| b)
}

fn tokens(model: &[u8]) -> Option<u64> {
    let mut raw = field(field(model, 9)?, 10)?;
    while !raw.is_empty() {
        let (tag, wire) = decode_key(&mut raw).ok()?;
        if tag == 1 && wire == WireType::Varint {
            return decode_varint(&mut raw).ok();
        }
        skip_field(wire, tag, &mut raw, DecodeContext::default()).ok()?;
    }
    None
}

fn usage(bytes: &[u8]) -> Option<Reading> {
    let model = field(bytes, 1)?;
    let name = field(model, 21)
        .filter(|v| !v.is_empty())
        .or_else(|| field(model, 19))
        .and_then(|v| std::str::from_utf8(v).ok())
        .map(str::to_owned);
    let count = tokens(model);
    (name.is_some() || count.is_some()).then_some((name, count))
}

pub(super) fn read(store: &Path, id: &str) -> Option<Reading> {
    let db = database(&store.join(format!("{id}.db")))?;
    let mut query = db
        .prepare(
            "SELECT data FROM gen_metadata WHERE length(data)<=131072 ORDER BY idx DESC LIMIT 5",
        )
        .ok()?;
    let mut rows = query.query([]).ok()?;
    while let Some(r) = rows.next().ok()? {
        if let Some(v) = usage(r.get_ref(0).ok()?.as_blob().ok()?) {
            return Some(v);
        }
    }
    None
}

fn matches(bytes: &[u8], folder: &Path, depth: u8) -> bool {
    if depth == 0 {
        return false;
    }
    fields(bytes).unwrap_or_default().into_iter().any(|(_, v)| {
        let Some(uri) = v.strip_prefix(b"file:") else {
            return matches(v, folder, depth - 1);
        };
        let path = percent_encoding::percent_decode(uri.strip_prefix(b"//").unwrap_or(uri))
            .decode_utf8_lossy();
        Path::new(path.as_ref()) == folder
    })
}

fn parent(path: &Path, id: &str, folder: &Path) -> Option<bool> {
    let db = database(path)?;
    let mut query = db
        .prepare("SELECT data FROM trajectory_metadata_blob WHERE length(data)<=131072")
        .ok()?;
    let mut rows = query.query([]).ok()?;
    let mut found = false;
    while let Some(r) = rows.next().ok()? {
        let bytes = r.get_ref(0).ok()?.as_blob().ok()?;
        if field(bytes, 5).is_some_and(|v| !v.is_empty())
            || field(bytes, 6).is_some_and(|v| v.len() == 36 && v != id.as_bytes())
        {
            return Some(false);
        }
        found |= matches(bytes, folder, 32);
    }
    Some(found)
}

fn latest(store: &Path, folder: &Path, stop: &dyn Fn() -> bool) -> Option<String> {
    let mut candidates = vec![];
    for entry in fs::read_dir(store).ok()?.flatten() {
        if stop() || candidates.len() >= 16384 {
            return None;
        }
        let path = entry.path();
        if path.is_symlink() || path.extension().is_none_or(|s| s != "db") {
            continue;
        }
        let modified = entry.metadata().ok()?.modified().ok()?;
        let wal = path.with_extension("db-wal");
        let stamp = fs::metadata(wal)
            .and_then(|m| m.modified())
            .unwrap_or(modified);
        candidates.push((stamp.max(modified), path));
    }
    candidates.sort_unstable();
    for (_, path) in candidates.into_iter().rev() {
        if stop() {
            return None;
        }
        let id = path.file_stem()?.to_str()?;
        if parent(&path, id, folder) == Some(true) {
            return Some(id.into());
        }
    }
    None
}

pub(super) fn folder(
    store: &Path,
    row: &Value,
    claimed: &mut HashSet<String>,
    seen: &mut HashSet<String>,
    stop: &dyn Fn() -> bool,
) -> Option<Reading> {
    let folder = row["foreground_cwd"]
        .as_str()
        .filter(|v| !v.is_empty())
        .or_else(|| row["cwd"].as_str())?;
    if !seen.insert(folder.into()) {
        return None;
    }
    let id = latest(store, Path::new(folder), stop)?;
    if !claimed.insert(id.clone()) {
        return None;
    }
    read(store, &id)
}

#[test]
fn reads_model_and_context_tokens_from_local_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(dir.path().join("test.db")).unwrap();
    db.execute_batch("CREATE TABLE gen_metadata(idx INTEGER,data BLOB); INSERT INTO gen_metadata VALUES(1,x'0a0caa01036167794a045202082a');").unwrap();
    let (model, count) = read(dir.path(), "test").unwrap();
    assert_eq!(model.as_deref(), Some("agy"));
    assert_eq!(count, Some(42));
    assert!(usage(&[0x0a, 0x7f]).is_none());
}
