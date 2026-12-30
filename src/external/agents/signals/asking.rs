use crate::external::now;
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashSet},
    fs::{self, File},
    io::Read,
    path::Path,
};

const QUESTION_BYTES: u64 = 64 * 1024;
const QUESTIONS: usize = 200;

pub(crate) type Asking = HashSet<(Option<String>, Option<String>)>;

pub(crate) fn asking(dir: &Path) -> Asking {
    let Ok(entries) = fs::read_dir(dir) else {
        return Asking::new();
    };
    let mut paths = BTreeSet::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let matches = name
            .to_str()
            .is_some_and(|s| s.starts_with("signal-") && s.as_bytes().ends_with(b".json"));
        if !matches {
            continue;
        }
        paths.insert(entry.path());
        if paths.len() > QUESTIONS {
            paths.pop_last();
        }
    }
    let current = now();
    paths
        .into_iter()
        .filter_map(|path| unanswered(&path, current))
        .collect()
}

fn read_json(path: &Path, limit: u64) -> Option<Value> {
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit)
        .then(|| serde_json::from_slice(&bytes).ok())
        .flatten()
}

fn unanswered(path: &Path, now: f64) -> Option<(Option<String>, Option<String>)> {
    let value = read_json(path, QUESTION_BYTES)?;
    if value["kind"] != "question"
        || crate::domain::pr_tabs::truthy(&value["cleanup"])
        || value["deadline"].as_f64().is_none_or(|end| now >= end)
        || path.with_extension("answer").exists()
    {
        return None;
    }
    Some((
        value["workspace"].as_str().map(str::to_owned),
        value["pane"].as_str().map(str::to_owned),
    ))
}
