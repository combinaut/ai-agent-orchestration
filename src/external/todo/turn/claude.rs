use super::{human, tail};
use crate::{external::watch, paths::Paths};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct Prompt {
    at: i64,
    finished: bool,
    id: String,
    transcript: PathBuf,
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
    if prompt_id.is_empty() || !human(input["prompt"].as_str()?) {
        return None;
    }
    Some(Prompt {
        at: jiff::Timestamp::now().as_second(),
        finished: false,
        id: prompt_id.into(),
        transcript: input["transcript_path"].as_str()?.into(),
    })
}

pub(crate) fn record(paths: &Paths, id: &str, event: &str, input: &Value) {
    let path = marker(&paths.claude.root().join("coordinator"), id);
    let prompt = match event {
        "UserPromptSubmit" => submitted(input),
        "Stop" | "StopFailure" => read(&path).map(|mut p| {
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
    let bytes = tail(&path)?;
    let row = bytes
        .rsplit(|b| *b == b'\n')
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .find(|row| row["type"] == "user" && row["promptId"] == prompt.id)?;
    matches!(
        row["promptSource"].as_str()?,
        "typed" | "queued" | "suggestion_accepted"
    )
    .then_some((prompt.at, prompt.finished))
}
