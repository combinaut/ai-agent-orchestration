use crate::domain::reviews::{Candidate, Error, Result, Runtime, Source, Transcripts, token};
use prost::Message;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub(crate) struct Local;

fn root(var: &str, default: &str) -> PathBuf {
    env::var_os(var).filter(|s| !s.is_empty()).map_or_else(
        || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(default),
        PathBuf::from,
    )
}

fn file(path: &Path, source: Source) -> Option<Candidate> {
    let meta = path.metadata().ok()?;
    let modified = i64::try_from(
        meta.modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .ok()?;
    let text = if matches!(source, Source::Conversation) {
        conversation(path)
    } else if !meta.is_file() {
        Err("transcript is not a regular file".into())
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
    let mut path = root("AGY_HOME", ".gemini/antigravity-cli");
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
    let projects = root("CLAUDE_CONFIG_DIR", ".claude").join("projects");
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

fn matches_rollout(path: &Path, id: &str, session: &str, standalone: bool) -> Option<bool> {
    let line = BufReader::new(File::open(path).ok()?)
        .lines()
        .next()?
        .ok()?;
    let row: Value = serde_json::from_str(&line).ok()?;
    let meta = &row["payload"];
    let spawn = &meta["source"]["subagent"]["thread_spawn"];
    Some(if standalone {
        meta["id"] == id
    } else {
        spawn["parent_thread_id"] == session && spawn["agent_path"] == id
    })
}

fn codex(id: &str, session: &str, standalone: bool) -> Vec<Candidate> {
    let mut dirs = vec![root("CODEX_HOME", ".codex").join("sessions")];
    let mut found = Vec::new();
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                dirs.push(path);
            } else if kind.is_file()
                && entry.file_name().to_str().is_some_and(|s| {
                    s.starts_with("rollout-") && path.extension().is_some_and(|ext| ext == "jsonl")
                })
                && matches_rollout(&path, id, session, standalone) == Some(true)
            {
                if standalone {
                    found.extend(file(&path, Source::Codex));
                } else if let Ok(meta) = path.metadata()
                    && let Ok(time) = meta.modified()
                    && let Ok(age) = time.duration_since(UNIX_EPOCH)
                {
                    found.push(Candidate {
                        modified: i64::try_from(age.as_secs()).unwrap_or(i64::MAX),
                        source: Source::Codex,
                        text: Ok(String::new()),
                    });
                }
            }
        }
    }
    found
}

fn conversation_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

impl Transcripts for Local {
    fn candidates(&self, session: &str, id: &str, runtime: Option<Runtime>) -> Vec<Candidate> {
        let mut found = Vec::new();
        if runtime == Some(Runtime::Codex) || (runtime.is_none() && id.starts_with('/')) {
            return codex(id, session, runtime.is_some());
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
        if runtime.is_none() && conversation_id(id) {
            let path = root(
                "AGY_CONVERSATIONS_DIR",
                ".gemini/antigravity-cli/conversations",
            )
            .join(format!("{id}.db"));
            if !path.is_symlink()
                && let Some(db) = file(&path, Source::Conversation)
            {
                if db.text.is_err() && !found.iter().any(|c| matches!(c.source, Source::Agy)) {
                    return vec![db];
                }
                found.push(db);
            }
        }
        found
    }
}

#[derive(Message)]
struct Step {
    #[prost(uint32, tag = "1")]
    kind: u32,
    #[prost(message, repeated, tag = "19")]
    user: Vec<User>,
    #[prost(message, repeated, tag = "114")]
    system: Vec<System>,
}
#[derive(Message)]
struct User {
    #[prost(string, tag = "2")]
    text: String,
}
#[derive(Message)]
struct System {
    #[prost(string, tag = "1")]
    text: String,
}

fn conversation(path: &Path) -> Result<String> {
    let problem = |e: rusqlite::Error| Error::Invalid(format!("agy conversation cannot read: {e}"));
    let db =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(problem)?;
    let mut query = db
        .prepare("SELECT idx, step_payload FROM steps ORDER BY idx")
        .map_err(problem)?;
    let mut rows = query.query([]).map_err(problem)?;
    let mut first = None;
    while let Some(row) = rows.next().map_err(problem)? {
        let index: i64 = row.get(0).map_err(problem)?;
        let bytes = row
            .get_ref(1)
            .map_err(problem)?
            .as_blob()
            .map_err(|_| "agy conversation cannot read: step payload is not a blob")?;
        let step = Step::decode(bytes).map_err(|_| "invalid agy conversation step")?;
        if step.user.len() > 1 || (index == 0 && !step.system.is_empty() && !step.user.is_empty()) {
            return Err("ambiguous agy conversation step".into());
        }
        if let Some(user) = step.user.into_iter().next() {
            first.get_or_insert(user.text);
        } else if index == 0
            && step.kind == 101
            && let Some(system) = step.system.into_iter().next()
        {
            first.get_or_insert(system.text);
        }
    }
    first.ok_or_else(|| "missing agy conversation brief".into())
}

#[cfg(test)]
mod tests {
    use super::conversation_id;

    #[test]
    fn database_names_require_hyphenated_hex_ids() {
        assert!(conversation_id("ABCDEFAB-1234-abcd-abcd-123456789012"));
        for id in [
            "simple",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "zzzzzzzz-zzzz-zzzz-zzzz-zzzzzzzzzzzz",
        ] {
            assert!(!conversation_id(id));
        }
    }
}
