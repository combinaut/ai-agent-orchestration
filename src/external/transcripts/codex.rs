use super::{Candidate, Source, file, root};
use serde::Deserialize;
use std::{
    fs,
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

pub(super) enum Target<'a> {
    Session(&'a str),
    Child { session: &'a str, path: &'a str },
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

impl Target<'_> {
    pub(super) fn candidates(&self) -> Vec<Candidate> {
        let Some(home) = root("CODEX_HOME", ".codex") else {
            return Vec::new();
        };
        let mut dirs = vec![home.join("sessions")];
        let mut found = Vec::new();
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            found.extend(
                entries
                    .flatten()
                    .filter_map(|entry| self.visit(&entry, &mut dirs)),
            );
        }
        found
    }

    fn visit(&self, entry: &fs::DirEntry, dirs: &mut Vec<PathBuf>) -> Option<Candidate> {
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            return None;
        }
        let kind = entry.file_type().ok()?;
        if kind.is_dir() {
            dirs.push(entry.path());
            return None;
        }
        if !kind.is_file()
            || !entry
                .file_name()
                .as_encoded_bytes()
                .starts_with(b"rollout-")
            || entry.path().extension()? != "jsonl"
        {
            return None;
        }
        self.rollout(&entry.path())
    }

    fn rollout(&self, path: &Path) -> Option<Candidate> {
        let line = BufReader::new(File::open(path).ok()?)
            .lines()
            .next()?
            .ok()?;
        match self {
            Self::Session(id) => {
                let meta = serde_json::from_str::<Rollout<Session>>(&line)
                    .ok()?
                    .payload;
                (meta.id == *id).then(|| file(path, Source::Codex))?
            }
            Self::Child {
                session,
                path: agent,
            } => {
                let spawn = serde_json::from_str::<Rollout<Child>>(&line)
                    .ok()?
                    .payload
                    .source
                    .subagent
                    .thread_spawn;
                if spawn.parent_thread_id != *session || spawn.agent_path != *agent {
                    return None;
                }
                Some(Candidate {
                    source: Source::Codex,
                    modified: super::modified(&path.metadata().ok()?)?,
                    text: Ok(String::new()),
                })
            }
        }
    }
}
