use super::{Candidate, Source, file, root};
use serde::Deserialize;
use std::{
    fs,
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
fn matches_rollout(path: &Path, id: &str, session: &str, standalone: bool) -> Option<bool> {
    let line = BufReader::new(File::open(path).ok()?)
        .lines()
        .next()?
        .ok()?;
    rollout_matches(&line, id, session, standalone)
}

#[derive(Deserialize)]
struct Rollout<T> {
    payload: T,
}
#[derive(Deserialize)]
struct Session {
    id: String,
}
#[derive(Deserialize)]
struct Child {
    source: SpawnSource,
}
#[derive(Deserialize)]
struct SpawnSource {
    subagent: Subagent,
}
#[derive(Deserialize)]
struct Subagent {
    thread_spawn: Spawn,
}
#[derive(Deserialize)]
struct Spawn {
    parent_thread_id: String,
    agent_path: String,
}

fn rollout_matches(line: &str, id: &str, session: &str, standalone: bool) -> Option<bool> {
    if standalone {
        let meta = serde_json::from_str::<Rollout<Session>>(line).ok()?.payload;
        Some(meta.id == id)
    } else {
        let spawn = serde_json::from_str::<Rollout<Child>>(line)
            .ok()?
            .payload
            .source
            .subagent
            .thread_spawn;
        Some(spawn.parent_thread_id == session && spawn.agent_path == id)
    }
}

struct Search<'a> {
    id: &'a str,
    session: &'a str,
    standalone: bool,
    dirs: Vec<PathBuf>,
    found: Vec<Candidate>,
}

pub(super) fn codex(id: &str, session: &str, standalone: bool) -> Vec<Candidate> {
    let mut search = Search {
        id,
        session,
        standalone,
        dirs: root("CODEX_HOME", ".codex")
            .map(|p| p.join("sessions"))
            .into_iter()
            .collect(),
        found: Vec::new(),
    };
    while let Some(dir) = search.dirs.pop() {
        search.scan(&dir);
    }
    search.found
}

impl Search<'_> {
    fn scan(&mut self, dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            self.visit(&entry);
        }
    }

    fn visit(&mut self, entry: &fs::DirEntry) {
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            return;
        }
        let Ok(kind) = entry.file_type() else { return };
        if kind.is_dir() {
            self.dirs.push(entry.path());
            return;
        }
        if kind.is_file() {
            self.found.extend(rollout(
                &entry.path(),
                self.id,
                self.session,
                self.standalone,
            ));
        }
    }
}

fn rollout(path: &Path, id: &str, session: &str, standalone: bool) -> Option<Candidate> {
    if !path.file_name()?.to_str()?.starts_with("rollout-")
        || path.extension()? != "jsonl"
        || !matches_rollout(path, id, session, standalone)?
    {
        return None;
    }
    if standalone {
        return file(path, Source::Codex);
    }
    let age = path
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?;
    Some(Candidate {
        modified: i64::try_from(age.as_secs()).unwrap_or(i64::MAX),
        source: Source::Codex,
        text: Ok(String::new()),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standalone_rollout_belongs_to_session() {
        let line = r#"{"payload":{"id":"a","source":"cli"}}"#;
        assert_eq!(rollout_matches(line, "a", "worker", true), Some(true));
        assert_eq!(rollout_matches(line, "b", "worker", true), Some(false));
    }
}
