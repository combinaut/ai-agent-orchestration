#[cfg(any(feature = "remote", test))]
use super::decode_state;
use crate::domain::todo::{Error, Hidden};
#[cfg(any(feature = "remote", test))]
use crate::{
    domain::{
        settings::Values,
        todo::{State, Visibility, follow::Row, truthy},
    },
    paths::Paths,
};
#[cfg(any(feature = "remote", test))]
use serde_json::Value;
#[cfg(any(feature = "remote", test))]
use std::{collections::HashSet, fs, path::PathBuf};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
#[cfg(any(feature = "remote", test))]
const MAX_QUEUED_FILES: usize = 128;
#[cfg(any(feature = "remote", test))]
const MAX_QUEUED_BYTES: u64 = 64 * 1024;

#[cfg(any(feature = "remote", test))]
pub(crate) struct ReadPaths {
    pub output: PathBuf,
    pub state: PathBuf,
    pub hidden: PathBuf,
    pub queue: PathBuf,
}

#[cfg(any(feature = "remote", test))]
#[derive(Default)]
pub(crate) struct ReadRows {
    pub open: Vec<Row>,
    pub due: HashSet<String>,
    pub snoozed: usize,
}

#[cfg(any(feature = "remote", test))]
pub(crate) fn paths(paths: &Paths, values: &Values) -> ReadPaths {
    let coordinator = paths.claude.root().join("coordinator");
    let resolve = |key: &str, default: &str| {
        let raw = values
            .get(key)
            .filter(|v| !v.is_empty())
            .map_or_else(|| coordinator.join(default), PathBuf::from);
        paths.claude.runtime_file(raw)
    };
    let output = resolve("ORCH_USER_TODO_OUTPUT", "user-todo.md");
    let state = resolve("ORCH_USER_TODO_STATE", "user-todo.state.json");
    let hidden = output.with_file_name("user-todo-state.json");
    let queue = coordinator.join("todo-answers");
    ReadPaths {
        output,
        state,
        hidden,
        queue,
    }
}

fn read_bounded(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("oversized file: {}", path.display()),
        ));
    }
    Ok(Some(bytes))
}

pub(crate) fn read_hidden(path: &Path) -> Result<Hidden, Error> {
    let Some(bytes) = read_bounded(path, MAX_FILE_BYTES)? else {
        return Ok(Hidden::default());
    };
    Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(any(feature = "remote", test))]
fn read_state(path: &Path) -> Result<State, Error> {
    let Some(bytes) = read_bounded(path, MAX_FILE_BYTES)? else {
        return Ok(State::default());
    };
    Ok(decode_state(path, &bytes))
}

#[cfg(any(feature = "remote", test))]
pub(crate) fn read_rows(paths: &ReadPaths, now: f64) -> Result<ReadRows, Error> {
    let Some(raw) = read_bounded(&paths.output, MAX_FILE_BYTES)? else {
        return Ok(ReadRows::default());
    };
    let markdown =
        String::from_utf8(raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let rows = read_state(&paths.state)?.rows(&markdown);
    let hidden = read_hidden(&paths.hidden)?;
    Ok(collect_visible(rows, &hidden, now))
}

#[cfg(any(feature = "remote", test))]
fn collect_visible(rows: Vec<Row>, hidden: &Hidden, now: f64) -> ReadRows {
    let mut out = ReadRows::default();
    let mut seen = HashSet::new();
    for row in rows {
        if !seen.insert(row.id.clone()) {
            continue;
        }
        match hidden.visibility(row.wait(), now) {
            Visibility::Dismissed => {}
            Visibility::Later(_) => out.snoozed += 1,
            Visibility::Due => {
                out.due.insert(row.id.clone());
                out.open.push(row);
            }
            Visibility::Open => out.open.push(row),
        }
    }
    out
}

#[cfg(any(feature = "remote", test))]
pub(crate) fn read_queued(dir: &Path) -> io::Result<Vec<Value>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut rows = Vec::new();
    for entry in entries.flatten().take(MAX_QUEUED_FILES) {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "json")
            && let Some(value) = parse_queued(&path)
        {
            rows.push(value);
        }
    }
    rows.sort_by(|a, b| {
        a["at"]
            .as_f64()
            .unwrap_or_default()
            .total_cmp(&b["at"].as_f64().unwrap_or_default())
    });
    Ok(rows)
}

#[cfg(any(feature = "remote", test))]
fn parse_queued(path: &Path) -> Option<Value> {
    let bytes = read_bounded(path, MAX_QUEUED_BYTES).ok()??;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    (!truthy(&value["discarded"]) && !truthy(&value["delivered_at"])).then_some(value)
}

#[cfg(test)]
mod tests;
