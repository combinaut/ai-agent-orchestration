use crate::{external::watch, paths::Paths};
use serde_json::Value;
mod claude;
pub(crate) use claude::record;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub(crate) fn latest(base: &Path, owner: &str) -> Option<(i64, bool)> {
    let binding = watch::native::architect_binding(base, owner).ok()?;
    let id = binding["session_id"].as_str()?;
    let chat = if binding["runtime"] == "codex" {
        codex_turn(id)
    } else {
        claude::latest(base, id)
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
    {
        return None;
    }
    last_prompt(&tail(&path)?)
}

fn tail(path: &Path) -> Option<Vec<u8>> {
    if !path.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let start = file.metadata().ok()?.len().saturating_sub(256 * 1024);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    file.take(256 * 1024).read_to_end(&mut tail).ok()?;
    Some(tail)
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
        if matches!(
            payload["type"].as_str(),
            Some("task_complete" | "turn_aborted")
        ) {
            ended = true;
        }
        let Some(text) = user_text(payload) else {
            continue;
        };
        if !human(text) {
            ended = false;
            continue;
        }
        let at = row["timestamp"].as_str()?.parse::<jiff::Timestamp>().ok()?;
        return Some((at.as_second(), ended));
    }
    None
}

fn user_text(payload: &Value) -> Option<&str> {
    let item = &payload["item"];
    match payload["type"].as_str()? {
        "user_message" => payload["message"].as_str(),
        "item_completed" if item["type"] == "UserMessage" => {
            let block = &item["content"][0];
            (block["type"] == "text")
                .then(|| block["text"].as_str())
                .flatten()
        }
        _ => None,
    }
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
