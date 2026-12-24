use super::{Error, Paths, Result, watch};
use crate::{Quota, external::popup};
use serde_json::{Value, json};
use std::{env, path::Path};

fn read(path: &Path) -> Result<Value> {
    if !path.try_exists()? {
        return Ok(json!({}));
    }
    let state: Value = serde_json::from_str(&watch::read(path, 1024 * 1024)?)?;
    if !state.is_object() {
        return Err(Error::Invalid("invalid quota state".into()));
    }
    Ok(state)
}

fn save(path: &Path, state: &Value) -> Result<()> {
    watch::atomic(path, &serde_json::to_vec(state)?)
}

fn due(path: &Path) -> Result<bool> {
    let _guard = popup::lock(&path.with_extension("lock"))?;
    let mut state = read(path)?;
    if !Quota::poll(&mut state, popup::now()) {
        return Ok(false);
    }
    save(path, &state)?;
    Ok(true)
}

pub(super) fn poll(paths: &Paths) -> Result<()> {
    if env::var("HERDR_ENV").as_deref() != Ok("1") {
        return Ok(());
    }
    let Ok(socket) = env::var("HERDR_SOCKET_PATH") else {
        return Ok(());
    };
    if socket.is_empty() || super::values()?["ORCH_HERDR_QUOTA_POPUP"] == "0" {
        return Ok(());
    }
    poll_socket(paths, &socket)
}

fn poll_socket(paths: &Paths, socket: &str) -> Result<()> {
    let path = paths.quota();
    std::fs::create_dir_all(
        path.parent()
            .ok_or_else(|| Error::Invalid("missing quota directory".into()))?,
    )?;
    if !due(&path)? {
        return Ok(());
    }
    super::usage::refresh(paths)?;
    let cache = paths.claude.usage_dir().join("usage-cache.json");
    let Some(quota) =
        Quota::configured(&read(&cache)?).map_err(|e| Error::Invalid(e.to_string()))?
    else {
        return Ok(());
    };
    stage(&path, socket, &quota)
}

fn stage(path: &Path, socket: &str, quota: &Quota) -> Result<()> {
    let guard = popup::lock(&path.with_extension("lock"))?;
    let mut state = read(path)?;
    let prior = state.clone();
    let now = popup::now();
    let Some(alert) = quota.stage(&mut state, socket, now) else {
        return Ok(());
    };
    if prior["active"].as_object().is_some_and(|active| {
        active.values().any(|a| {
            a["key"] == alert["key"]
                && a["at"].as_f64().is_some_and(|at| {
                    (0.0..crate::domain::usage::POLL_SECONDS).contains(&(now - at))
                })
        })
    }) || popup::occupied()?
    {
        return Ok(());
    }
    save(path, &state)?;
    drop(guard);
    if let Err(error) = popup::open("quota") {
        rollback(path, socket, &alert, &prior)?;
        return Err(error.into());
    }
    Ok(())
}

fn rollback(path: &Path, socket: &str, alert: &Value, prior: &Value) -> Result<()> {
    let _guard = popup::lock(&path.with_extension("lock"))?;
    let mut state = read(path)?;
    if state["active"][socket] != *alert
        || state["windows"]
            .get(alert["key"].as_str().unwrap_or_default())
            .is_some()
    {
        return Ok(());
    }
    if let Some(active) = state["active"].as_object_mut() {
        active.remove(socket);
        if let Some(old) = prior["active"].get(socket) {
            active.insert(socket.into(), old.clone());
        }
    }
    save(path, &state)
}
