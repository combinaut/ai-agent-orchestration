use crate::domain::reviews::{Candidate, Error, Runtime, Source, Transcripts, token};
mod codex;
mod conversation;
use codex::Target;
use conversation::{conversation, database};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub(crate) struct Local;

fn root(var: &str, default: &str) -> Option<PathBuf> {
    env::var_os(var)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let home = PathBuf::from(env::var_os("HOME")?);
            home.is_absolute().then(|| home.join(default))
        })
}

fn modified(meta: &fs::Metadata) -> Option<i64> {
    i64::try_from(
        meta.modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .ok()
}

fn file(path: &Path, source: Source) -> Option<Candidate> {
    let meta = path.metadata().ok()?;
    let modified = modified(&meta)?;
    let text = if matches!(source, Source::Conversation) {
        conversation(path)
    } else if !meta.is_file() {
        Err(Error::NotFile)
    } else {
        fs::read_to_string(path).map_err(Error::from)
    };
    Some(Candidate {
        source,
        modified,
        text,
    })
}

fn brain(id: &str) -> Option<Candidate> {
    let mut path = root("AGY_HOME", ".gemini/antigravity-cli")?;
    for part in [
        "brain",
        id,
        ".system_generated",
        "logs",
        "transcript_full.jsonl",
    ] {
        path.push(part);
        if path.is_symlink() {
            return None;
        }
    }
    file(&path, Source::Agy)
}

fn claude(id: &str, session: &str, standalone: bool) -> Option<Candidate> {
    let projects = root("CLAUDE_CONFIG_DIR", ".claude")?.join("projects");
    let relative = if standalone {
        format!("{id}.jsonl")
    } else {
        format!("{session}/subagents/agent-{id}.jsonl")
    };
    fs::read_dir(projects)
        .ok()?
        .flatten()
        .filter(|dir| !dir.file_name().as_encoded_bytes().starts_with(b"."))
        .find_map(|dir| file(&dir.path().join(&relative), Source::Claude))
}

impl Transcripts for Local {
    fn candidates(&self, session: &str, id: &str, runtime: Option<Runtime>) -> Vec<Candidate> {
        let mut found = Vec::new();
        if runtime == Some(Runtime::Codex) {
            return Target::Session(id).candidates();
        }
        if runtime.is_none() && id.starts_with('/') {
            return Target::Child { session, path: id }.candidates();
        }
        if !token(id) {
            return found;
        }
        if runtime.is_none() || runtime == Some(Runtime::Claude) {
            found.extend(claude(id, session, runtime.is_some()));
        }
        if runtime.is_none() || runtime == Some(Runtime::Agy) {
            found.extend(brain(id));
        }
        if runtime.is_none()
            && let Some(db) = database(id)
        {
            if db.text.is_err() && !found.iter().any(|c| matches!(c.source, Source::Agy)) {
                return vec![db];
            }
            found.push(db);
        }
        found
    }
}
