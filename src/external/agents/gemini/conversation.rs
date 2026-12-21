use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
use rusqlite::{Connection, OpenFlags};
use std::{fs, path::Path, time::Duration};

pub(crate) fn resolve(home: &Path, tree: &Path) -> Option<String> {
    let store = home.join(".gemini/antigravity-cli/conversations");
    let resolved = tree.canonicalize().ok();
    let paths = [tree, resolved.as_deref().unwrap_or(tree)];
    let mut found = None;
    for entry in fs::read_dir(store).ok()? {
        let path = entry.ok()?.path();
        if path.is_symlink() || path.extension().is_none_or(|e| e != "db") {
            continue;
        }
        let id = path.file_stem()?.to_str()?;
        if !identifier(id) {
            return None;
        }
        if matches(&path, &paths)? && found.replace(id.to_lowercase()).is_some() {
            return None;
        }
    }
    found
}

fn identifier(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

fn matches(path: &Path, paths: &[&Path]) -> Option<bool> {
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(Duration::from_millis(100)).ok()?;
    db.progress_handler(1_000_000, Some(|| true)).ok()?;
    let mut stmt = db
        .prepare("SELECT data FROM trajectory_metadata_blob")
        .ok()?;
    let mut rows = stmt.query([]).ok()?;
    while let Some(row) = rows.next().ok()? {
        let bytes = row.get_ref(0).ok()?.as_blob().ok()?;
        if contains(bytes, paths, 32)? {
            return Some(true);
        }
    }
    Some(false)
}

fn contains(mut bytes: &[u8], paths: &[&Path], depth: u8) -> Option<bool> {
    while !bytes.is_empty() {
        let (tag, wire) = decode_key(&mut bytes).ok()?;
        if wire != WireType::LengthDelimited {
            skip_field(wire, tag, &mut bytes, DecodeContext::default()).ok()?;
            continue;
        }
        let len = usize::try_from(decode_varint(&mut bytes).ok()?).ok()?;
        let (value, rest) = bytes.split_at_checked(len)?;
        bytes = rest;
        if matching_field(value, paths, depth) {
            return Some(true);
        }
    }
    Some(false)
}

fn matching_field(value: &[u8], paths: &[&Path], depth: u8) -> bool {
    let Some(uri) = value.strip_prefix(b"file:") else {
        return depth > 1 && contains(value, paths, depth - 1) == Some(true);
    };
    let raw = uri.strip_prefix(b"//").unwrap_or(uri);
    paths
        .iter()
        .any(|p| same_path(raw, p.as_os_str().as_encoded_bytes()))
}

fn same_path(mut uri: &[u8], path: &[u8]) -> bool {
    for &byte in path {
        if uri.starts_with(b"%")
            && let Some(hex) = uri.get(1..3)
            && std::str::from_utf8(hex)
                .ok()
                .and_then(|s| u8::from_str_radix(s, 16).ok())
                == Some(byte)
        {
            uri = &uri[3..];
            continue;
        }
        let Some(rest) = uri.strip_prefix(&[byte]) else {
            return false;
        };
        uri = rest;
    }
    uri.is_empty() || uri == b"/"
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unique_database() {
        let home = tempfile::tempdir().unwrap();
        let store = home.path().join(".gemini/antigravity-cli/conversations");
        fs::create_dir_all(&store).unwrap();
        let id = "11111111-1111-1111-1111-111111111111";
        let file = store.join(format!("{id}.db"));
        let db = Connection::open(&file).unwrap();
        db.execute_batch("CREATE TABLE trajectory_metadata_blob(data BLOB)")
            .unwrap();
        db.execute(
            "INSERT INTO trajectory_metadata_blob VALUES (?)",
            [b"\x0a\x09file:///a".as_slice()],
        )
        .unwrap();
        drop(db);
        assert_eq!(resolve(home.path(), Path::new("/a")).as_deref(), Some(id));
        fs::copy(file, store.join("22222222-2222-2222-2222-222222222222.db")).unwrap();
        assert_eq!(resolve(home.path(), Path::new("/a")), None);
    }
    #[test]
    fn worktree() {
        assert!(same_path(b"/a%20b", b"/a b"));
        assert_eq!(
            contains(b"\x0a\x09file:///a", &[Path::new("/a")], 32),
            Some(true)
        );
        assert_eq!(contains(b"\x0a\xff", &[], 32), None);
    }
}
