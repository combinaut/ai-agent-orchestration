use super::{File, Path, PathBuf, Read, Seek, SeekFrom, Value, files, token_count};
const LIMIT: u64 = 256 * 1024;
pub(super) fn locate(root: &Path, id: &str) -> Option<PathBuf> {
    let suffix = format!("-{id}.jsonl");
    let mut dirs = vec![root.to_owned()];
    let mut remaining = 4096usize;
    while let Some(dir) = dirs.pop() {
        let entries = files(&dir).ok()?;
        remaining = remaining.checked_sub(entries.len())?;
        if let Some(p) = entries.iter().find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(&suffix))
        }) {
            return Some(p.clone());
        }
        dirs.extend(
            entries
                .into_iter()
                .filter(|p| p.is_dir() && !p.is_symlink()),
        );
    }
    None
}
fn pick_model(head: &[u8], chunk: &[u8], fallback: Option<String>) -> Option<String> {
    turn(chunk).or(fallback).or_else(|| turn(head))
}

#[cfg(feature = "remote")]
pub(super) fn model(path: &Path, id: &str, fallback: Option<String>) -> Option<String> {
    let (head, chunk) = read_edges(path, id)?;
    pick_model(&head, &chunk, fallback)
}

pub(super) fn usage(path: &Path, id: &str, model: Option<String>) -> Option<Value> {
    let (head, chunk) = read_edges(path, id)?;
    let mut data = chunk.split(|b| *b == b'\n').rev().find_map(token_count)?;
    data["model"] = pick_model(&head, &chunk, model).into();
    Some(data)
}

fn read_edges(path: &Path, id: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut f = File::open(path).ok()?;
    let mut head = vec![];
    f.by_ref().take(LIMIT).read_to_end(&mut head).ok()?;
    if let Ok(header) = serde_json::from_slice::<Value>(head.split(|c| *c == b'\n').next()?)
        && header["type"] == "session_meta"
        && header["payload"]["id"] != id
    {
        return None;
    }
    let offset = f.metadata().ok()?.len().saturating_sub(LIMIT);
    let mut tail = vec![];
    f.seek(SeekFrom::Start(offset.saturating_sub(1))).ok()?;
    f.take(LIMIT + 1).read_to_end(&mut tail).ok()?;
    if offset > 0 {
        tail.drain(..=tail.iter().position(|b| *b == b'\n')?);
    }
    Some((head, tail))
}
fn turn(bytes: &[u8]) -> Option<String> {
    bytes.split(|b| *b == b'\n').rev().find_map(|l| {
        let event: Value = serde_json::from_slice(l).ok()?;
        if event["type"] != "turn_context" {
            return None;
        }
        Some(event["payload"]["model"].as_str()?.to_owned())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tail_starts_at_the_first_complete_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.jsonl");
        let bytes = format!("{}\nfirst\nlast\n", "x".repeat(256 * 1024));
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(read_edges(&path, "a").unwrap().1, b"first\nlast\n");
    }

    #[test]
    fn fallback_checks_session_identity() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("rollout-a.jsonl"),r#"{"type":"session_meta","payload":{"id":"a"}}
{"type":"turn_context","payload":{"model":"gpt-a"}}
{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"total_tokens":7}}}}"#).unwrap();
        let path = locate(d.path(), "a").unwrap();
        assert!(usage(&path, "b", None).is_none());
        assert_eq!(usage(&path, "a", None).unwrap()["model"], "gpt-a");
    }
}
