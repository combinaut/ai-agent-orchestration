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

pub(crate) fn record(paths: &Paths, id: &str, event: &str) {
    let path = marker(&paths.claude.root().join("coordinator"), id);
    let turn = match event {
        "UserPromptSubmit" => (jiff::Timestamp::now().as_second(), false),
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
    if binding["runtime"] != "codex" {
        return read(&marker(base, id));
    }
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
            Some("user_message") => {
                let text = payload["message"].as_str()?;
                human(text).then_some(())?;
                let at = row["timestamp"].as_str()?.parse::<jiff::Timestamp>().ok()?;
                return Some((at.as_second(), ended));
            }
            _ => {}
        }
    }
    None
}

fn human(text: &str) -> bool {
    let text = text.trim_start();
    !text.is_empty()
        && ![
            "TODO ",
            "[orch",
            "<",
            "## AGENTS.md",
            "# AGENTS.md",
            "From your architect:",
        ]
        .iter()
        .any(|prefix| text.starts_with(prefix))
}

#[test]
fn codex_matches_the_end_of_the_latest_human_turn() {
    let event=br#"{"timestamp":"2027-01-01T00:00:01Z","type":"event_msg","payload":{"type":"user_message","message":"yes"}}"#;
    let end = br#"{"type":"event_msg","payload":{"type":"task_complete"}}"#;
    assert_eq!(last_prompt(event), Some((1_798_761_601, false)));
    assert_eq!(
        last_prompt(&[event.as_slice(), b"\n", end].concat()),
        Some((1_798_761_601, true))
    );
    assert!(!human("TODO CHECK still waiting?"));
}
