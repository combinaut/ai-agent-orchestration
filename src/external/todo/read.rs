use crate::domain::todo::{Error, Hidden};
use crate::{
    domain::{
        settings::Values,
        todo::{State, Visibility, follow::Row},
    },
    paths::Paths,
};
use std::{collections::HashSet, path::PathBuf};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

pub(crate) struct ReadPaths {
    pub output: PathBuf,
    pub state: PathBuf,
    pub hidden: PathBuf,
}

#[derive(Default)]
pub(crate) struct ReadRows {
    pub inactive_sources: std::collections::BTreeSet<String>,
    pub open: Vec<Row>,
    pub later: Vec<Row>,
    pub published: bool,
    pub due: HashSet<String>,
    pub snoozed: usize,
}

pub(crate) fn queue(paths: &Paths) -> PathBuf {
    paths.claude.root().join("coordinator/todo-answers")
}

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
    ReadPaths {
        output,
        state,
        hidden,
    }
}

pub(crate) fn read_bounded(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    if let Ok(meta) = path.metadata()
        && !meta.is_file()
    {
        return Err(io::Error::other("expected a regular file"));
    }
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

fn read_hidden(path: &Path) -> Result<Hidden, Error> {
    let Some(bytes) = read_bounded(path, MAX_FILE_BYTES)? else {
        return Ok(Hidden::default());
    };
    Ok(serde_json::from_slice(&bytes)?)
}

fn read_state(path: &Path) -> Result<State, Error> {
    let Some(bytes) = read_bounded(path, MAX_FILE_BYTES)? else {
        return Ok(State::default());
    };
    Ok(serde_json::from_slice(&bytes)?)
}

pub(crate) fn read_rows(paths: &ReadPaths, now: f64) -> Result<ReadRows, Error> {
    let Some(raw) = read_bounded(&paths.output, MAX_FILE_BYTES)? else {
        return Ok(ReadRows {
            inactive_sources: read_state(&paths.state)?.presence.inactive_sources,
            ..ReadRows::default()
        });
    };
    let markdown =
        String::from_utf8(raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    validate(&markdown)?;
    let state = read_state(&paths.state)?;
    let rows = state.rows(&markdown);
    let hidden = read_hidden(&paths.hidden)?;
    let mut result = collect_visible(rows, &hidden, now);
    result.open.retain(|row| {
        if state.review.held(&row.id) {
            result.later.push(row.clone());
            return false;
        }
        true
    });
    result.inactive_sources = state.presence.inactive_sources;
    Ok(result)
}

fn collect_visible(rows: Vec<Row>, hidden: &Hidden, now: f64) -> ReadRows {
    let mut out = ReadRows {
        published: true,
        ..ReadRows::default()
    };
    let mut seen = HashSet::new();
    for row in rows {
        if !seen.insert(row.id.clone()) {
            continue;
        }
        match hidden.visibility(row.wait(), now) {
            Visibility::Dismissed => {}
            Visibility::Later(_) => {
                out.snoozed += 1;
                out.later.push(row);
            }
            Visibility::Due => {
                out.due.insert(row.id.clone());
                out.open.push(row);
            }
            Visibility::Open => out.open.push(row),
        }
    }
    out
}

fn validate(raw: &str) -> io::Result<()> {
    if raw.is_empty() || raw == "Nothing waits on you.\n" {
        return Ok(());
    }
    let mut heading = false;
    let mut item = false;
    for line in raw.lines().filter(|s| !s.trim().is_empty()) {
        if let Some(name) = line.strip_prefix("## ")
            && !name.trim().is_empty()
            && (!heading || item)
        {
            heading = true;
            item = false;
        } else if heading
            && line
                .strip_prefix("- ")
                .is_some_and(|text| !text.trim().is_empty())
        {
            item = true;
        } else {
            return Err(io::Error::other("invalid wait"));
        }
    }
    if !item || !raw.ends_with('\n') {
        return Err(io::Error::other("incomplete wait"));
    }
    Ok(())
}

mod answers;
pub(crate) use answers::read_queued;
#[cfg(test)]
mod tests;
