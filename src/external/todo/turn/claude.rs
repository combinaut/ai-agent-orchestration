use super::human;
use crate::{external::watch, paths::Paths};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
struct Prompt {
    at: i64,
    finished: bool,
    id: String,
    transcript: PathBuf,
    #[serde(default)]
    offset: u64,
}

fn marker(base: &Path, id: &str) -> PathBuf {
    let name = hex::encode(Sha256::digest(id));
    base.join("watchers/todo-turns").join(name)
}

fn read(path: &Path) -> Option<Prompt> {
    serde_json::from_str(&watch::read(path, 8192).ok()?).ok()
}

fn submitted(input: &Value) -> Option<Prompt> {
    let prompt_id = input["prompt_id"].as_str()?;
    if prompt_id.is_empty() || !owner_text(input["prompt"].as_str()?) {
        return None;
    }
    session(input, prompt_id)
}

fn session(input: &Value, prompt_id: &str) -> Option<Prompt> {
    let transcript = PathBuf::from(input["transcript_path"].as_str()?);
    Some(Prompt {
        at: jiff::Timestamp::now().as_second(),
        finished: false,
        id: prompt_id.into(),
        offset: transcript.metadata().map_or(0, |m| m.len()),
        transcript,
    })
}

pub(crate) fn record(paths: &Paths, id: &str, event: &str, input: &Value) {
    let path = marker(&paths.claude.root().join("coordinator"), id);
    let prompt = match event {
        "UserPromptSubmit" => submitted(input),
        "SessionStart" => read(&path).or_else(|| session(input, "")),
        "Stop" | "StopFailure" => read(&path).or_else(|| session(input, "")).map(|mut p| {
            p.finished = true;
            p
        }),
        _ => None,
    };
    let Some(prompt) = prompt else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec(&prompt) {
        let _ = watch::atomic(&path, &bytes);
    }
}

pub(super) fn latest(base: &Path, id: &str) -> Option<(i64, bool)> {
    let prompt = read(&marker(base, id))?;
    let path = prompt.transcript.canonicalize().ok()?;
    if !path.ends_with(format!("{id}.jsonl"))
        || !path.starts_with(base.parent()?.join("projects").canonicalize().ok()?)
    {
        return None;
    }
    if !path.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let end = len.saturating_sub(WINDOW);
    let mut at = scan(&mut file, end, id).ok()?;
    if prompt.offset < end {
        at = at.max(scan(&mut file, prompt.offset, id).ok()?);
    }
    Some((at?, prompt.finished))
}

const WINDOW: u64 = 1024 * 1024;

fn scan(file: &mut File, start: u64, id: &str) -> std::io::Result<Option<i64>> {
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(WINDOW).read_to_end(&mut bytes)?;
    let rows = bytes
        .split(|b| *b == b'\n')
        .filter(|line| !line.is_empty())
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok());
    Ok(rows.filter_map(|row| owner_time(&row, id)).max())
}

fn owner_time(row: &Value, id: &str) -> Option<i64> {
    if row["isSidechain"] == true || (row.get("sessionId").is_some() && row["sessionId"] != id) {
        return None;
    }
    let owner = match row["type"].as_str()? {
        "attachment" => queued(row),
        "user" => matches!(
            row["promptSource"].as_str()?,
            "typed" | "queued" | "suggestion_accepted"
        ),
        _ => false,
    };
    if !owner {
        return None;
    }
    let at = row["timestamp"].as_str()?.parse::<jiff::Timestamp>().ok()?;
    Some(at.as_second())
}

fn owner_text(text: &str) -> bool {
    text.trim_start().starts_with("<pasted_content") || human(text)
}

fn queued(row: &Value) -> bool {
    let a = &row["attachment"];
    if a["type"] != "queued_command" || a["origin"]["kind"] != "human" {
        return false;
    }
    let content = &a["prompt"];
    content
        .as_str()
        .or_else(|| content[0]["text"].as_str())
        .is_some_and(owner_text)
}
