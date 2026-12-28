use super::{Result, error, records};
use crate::domain::reviews::list::{
    hash,
    ledger::{Change, change},
};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::{
    env,
    fs::File,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};
pub(crate) fn folder() -> Result<PathBuf> {
    Ok(env::home_dir()
        .ok_or_else(|| error("missing HOME"))?
        .join(".cache/review-prs"))
}
pub(crate) fn snapshot(scope: &str) -> Result<PathBuf> {
    Ok(folder()?.join(format!("{}.json", &hash(&format!("review:{scope}"))[..12])))
}
pub(crate) fn read(path: &Path) -> Result<Option<Value>> {
    let file = match File::open(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let mut data = vec![];
    file.take(16 * 1024 * 1024 + 1).read_to_end(&mut data)?;
    if data.len() > 16 * 1024 * 1024 {
        return Err(error("oversized review state"));
    }
    let value: Value = serde_json::from_slice(&data)?;
    if !value.is_object() {
        return Err(error("dispatched state must be a JSON object"));
    }
    Ok(Some(value))
}
pub(crate) fn load() -> Result<Value> {
    Ok(read(&folder()?.join("dispatched.json"))?.unwrap_or_else(|| json!({})))
}
pub(crate) fn update(
    url: &str,
    sha: &str,
    action: &Change,
    mut mark: Value,
) -> Result<Option<Value>> {
    let dir = folder()?;
    records::create(&dir)?;
    let _lock = records::lock(&dir.join("dispatched.lock"))?;
    let mut data = load()?;
    mark["at"] = json!(format!("{:.6}", Timestamp::now()).replace('Z', "+00:00"));
    if !change(&mut data, url, sha, mark, action) {
        return Ok(None);
    }
    if data.to_string().len() > 16 * 1024 * 1024 {
        return Err(error("oversized review state"));
    }
    records::save(&dir.join("dispatched.json"), &data)?;
    Ok(Some(data[url]["heads"][sha].clone()))
}
