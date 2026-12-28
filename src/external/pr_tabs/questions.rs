use super::ownership::read;
use crate::external::now;
use std::{collections::HashSet, fs, path::Path};

const QUESTION_BYTES: u64 = 64 * 1024;
const QUESTIONS: usize = 200;

pub(super) type Asking = HashSet<(Option<String>, Option<String>)>;

pub(super) fn asking(dir: &Path) -> Asking {
    let Ok(entries) = fs::read_dir(dir) else {
        return Asking::new();
    };
    let mut paths = std::collections::BTreeSet::new();
    for entry in entries.flatten() {
        if !entry
            .file_name()
            .to_str()
            .is_some_and(|s| s.starts_with("signal-") && s.as_bytes().ends_with(b".json"))
        {
            continue;
        }
        paths.insert(entry.path());
        if paths.len() > QUESTIONS {
            paths.pop_last();
        }
    }
    let now = now();
    paths
        .into_iter()
        .filter_map(|path| unanswered(&path, now))
        .collect()
}

fn unanswered(path: &Path, now: f64) -> Option<(Option<String>, Option<String>)> {
    let value = read(path, QUESTION_BYTES)?;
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
