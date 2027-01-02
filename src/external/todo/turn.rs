use crate::{external::watch, paths::Paths};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

fn marker(base: &Path, id: &str) -> PathBuf {
    let name = hex::encode(Sha256::digest(id));
    base.join("watchers/todo-turns").join(name)
}

pub(crate) fn record(paths: &Paths, id: &str, event: &str, prompt: &str) {
    let path = marker(&paths.claude.root().join("coordinator"), id);
    let turn = match event {
        "UserPromptSubmit" if human(prompt) => (jiff::Timestamp::now().as_second(), false),
        "Stop" | "StopFailure" => {
            let Some((at, false)) = read(&path) else {
                return;
            };
            (at, true)
        }
        _ => return,
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec(&turn) {
        let _ = watch::atomic(&path, &bytes);
    }
}

fn read(path: &Path) -> Option<(i64, bool)> {
    serde_json::from_str(&watch::read(path, 128).ok()?).ok()
}

pub(crate) fn latest(base: &Path, owner: &str) -> Option<(i64, bool)> {
    let binding = watch::native::architect_binding(base, owner).ok()?;
    let id = binding["session_id"].as_str()?;
    let chat = if binding["runtime"] == "codex" {
        codex_turn(id)
    } else {
        read(&marker(base, id))
    };
    #[cfg(feature = "remote")]
    let chat = chat.max(taken(id));
    chat
}

#[cfg(feature = "remote")]
fn taken(id: &str) -> Option<(i64, bool)> {
    use rusqlite::{Connection, OpenFlags};
    let file = Paths::from_env()
        .ok()?
        .orch
        .state("remote")
        .canonicalize()
        .ok()?
        .join("log.db");
    let db = Connection::open_with_flags(
        file,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .ok()?;
    db.busy_timeout(std::time::Duration::ZERO).ok()?;
    let at = db
        .query_row(
            "SELECT max(changed) FROM messages WHERE session=?1 AND state='read'",
            [id],
            |row| row.get::<_, i64>(0),
        )
        .ok()?;
    Some((at, true))
}

fn codex_turn(id: &str) -> Option<(i64, bool)> {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(Paths::from_env().ok()?.claude.home().join(".codex")))?;
    codex(&home, id)
}

fn codex(home: &Path, id: &str) -> Option<(i64, bool)> {
    use rusqlite::{Connection, OpenFlags};
    let db = Connection::open_with_flags(
        home.join("state_5.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    db.busy_timeout(std::time::Duration::ZERO).ok()?;
    let path: String = db
        .query_row(
            "SELECT rollout_path FROM threads WHERE id=?1 AND archived=0",
            [id],
            |r| r.get(0),
        )
        .ok()?;
    let path = Path::new(&path).canonicalize().ok()?;
    if !path.starts_with(home.join("sessions").canonicalize().ok()?)
        || !path.to_str()?.ends_with(&format!("-{id}.jsonl"))
        || !path.is_file()
    {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let start = file.metadata().ok()?.len().saturating_sub(256 * 1024);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    file.take(256 * 1024).read_to_end(&mut tail).ok()?;
    last_prompt(&tail)
}

fn last_prompt(tail: &[u8]) -> Option<(i64, bool)> {
    let mut ended = false;
    for line in tail.rsplit(|b| *b == b'\n') {
        let Ok(row) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if row["type"] != "event_msg" {
            continue;
        }
        let payload = &row["payload"];
        match payload["type"].as_str() {
            Some("task_complete" | "turn_aborted") => ended = true,
            Some("user_message") if !human(payload["message"].as_str()?) => ended = false,
            Some("user_message") => {
                let at = row["timestamp"].as_str()?.parse::<jiff::Timestamp>().ok()?;
                return Some((at.as_second(), ended));
            }
            _ => {}
        }
    }
    None
}

fn human(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty()
        && !text.contains(" [alert ")
        && ![
            "TODO ",
            "todo: TODO ",
            "orch inbox",
            "orch remote take",
            "/loop",
            "Message Type:",
            "System:",
            "System note:",
            "Still waiting on these questions?",
            "workers: WORKER ",
            "context: RECYCLE-",
            "[orch",
            "<",
            "## AGENTS.md",
            "# AGENTS.md",
            "From your architect:",
        ]
        .iter()
        .any(|prefix| text.starts_with(prefix))
}

#[cfg(test)]
mod tests;
