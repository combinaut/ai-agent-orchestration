use super::{Paths, Release, check, identity, settings};
use crate::external::popup::{self, now};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub(super) fn folder() -> io::Result<PathBuf> {
    let paths = Paths::from_env().map_err(io::Error::other)?;
    Ok(env::var_os("ORCH_UPDATE_POPUP_DIR")
        .filter(|s| !s.is_empty())
        .map_or_else(
            || paths.claude.root().join("coordinator/update-popup"),
            PathBuf::from,
        ))
}

pub(super) fn read(path: &Path) -> Value {
    fs::File::open(path)
        .ok()
        .and_then(|f| serde_json::from_reader::<_, Value>(f.take(512 * 1024)).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn write(path: &Path, value: &Value) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.with_file_name("."))?;
    serde_json::to_writer(&mut temp, value)?;
    temp.flush()?;
    temp.persist(path)?;
    Ok(())
}

pub(super) fn change(edit: impl FnOnce(&mut Value, &Path) -> io::Result<()>) -> io::Result<Value> {
    let dir = folder()?;
    fs::create_dir_all(&dir)?;
    let _lock = popup::lock(&dir.join("update.lock"))?;
    let path = dir.join("update.json");
    let mut data = read(&path);
    edit(&mut data, &dir.join("update.remind"))?;
    write(&path, &data)?;
    Ok(data)
}

fn clear(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

pub(crate) fn decide(tag: &str, until: Option<f64>) -> io::Result<()> {
    change(|data, path| {
        data["shown_sha"] = json!(tag);
        if let Some(time) = until {
            data["remind_seq"] = json!(
                data["remind_seq"]
                    .as_u64()
                    .unwrap_or_default()
                    .saturating_add(1)
            );
            data["open_failed_at"] = Value::Null;
            data["dismissed_sha"] = Value::Null;
            write(path, &json!(time))
        } else {
            data["dismissed_sha"] = json!(tag);
            clear(path)
        }
    })?;
    Ok(())
}

pub(super) fn recent(value: &Value, seconds: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|at| (0.0..seconds).contains(&(now() - at)))
}

pub(crate) fn offer(id: &str) -> io::Result<Option<Release>> {
    let state = read(&folder()?.join("update.json"));
    let cached = state["identity"] == id && recent(&state["checked_at"], 900.);
    let release = if cached && !state["release"].is_null() {
        let r: Release = serde_json::from_value(state["release"].clone())?;
        r.newer()?.then_some(r)
    } else {
        check(10)?
    };
    if let Some(r) = &release
        && identity()? == id
    {
        change(|data, _| {
            data["shown_sha"] = json!(r.tag_name);
            Ok(())
        })?;
    }
    Ok(release)
}

pub(crate) fn watch() -> io::Result<()> {
    if env::var("HERDR_ENV").as_deref() != Ok("1")
        || env::var_os("HERDR_SOCKET_PATH").is_none_or(|s| s.is_empty())
    {
        return Ok(());
    }
    if settings::resolved().map_err(io::Error::other)?["ORCH_HERDR_UPDATE_POPUP"] != "1" {
        return Ok(());
    }
    super::installation()?;
    let dir = folder()?;
    fs::create_dir_all(&dir)?;
    let _watch = popup::lock(&dir.join("watch.lock"))?;
    let id = identity()?;
    let mut data = read(&dir.join("update.json"));
    if data["identity"] != id || !recent(&data["checked_at"], 900.) {
        data = refresh(&id)?;
    }
    launch(&dir, &data, &id)
}
fn launch(dir: &Path, data: &Value, id: &str) -> io::Result<()> {
    let Some(tag) = data["available_sha"].as_str() else {
        return Ok(());
    };
    let due = fs::read_to_string(dir.join("update.remind"))
        .ok()
        .and_then(|t| t.trim().parse::<f64>().ok())
        .is_some_and(|t| t <= now());
    if data["dismissed_sha"] == tag
        || data["shown_sha"] == tag && !due
        || recent(&data["open_failed_at"], 300.)
        || popup::occupied()?
    {
        return Ok(());
    }
    super::advisor::for_release(crate::external::doctor::Probes::default(), id, tag);
    if popup::occupied()? || identity()? != id {
        return Ok(());
    }
    let result = popup::open("update");
    change(|state, path| {
        if result.is_err() {
            state["open_failed_at"] = json!(now());
            return Ok(());
        }
        state["shown_sha"] = json!(tag);
        state["open_failed_at"] = Value::Null;
        if data["remind_seq"] == state["remind_seq"] {
            clear(path)?;
        }
        Ok(())
    })?;
    result
}

fn refresh(id: &str) -> io::Result<Value> {
    let result = check(10);
    let data = change(|state, path| {
        state["checked_at"] = json!(now());
        state["identity"] = json!(id);
        let Ok(release) = &result else {
            state["release"] = Value::Null;
            state["available_sha"] = Value::Null;
            return Ok(());
        };
        state["release"] = json!(release);
        state["available_sha"] = json!(release.as_ref().map(|r| &r.tag_name));
        if release.is_none() {
            clear(path)?;
        }
        Ok(())
    })?;
    result?;
    Ok(data)
}

pub(super) fn applied(tag: &str) -> io::Result<()> {
    change(|state, path| {
        if state["shown_sha"] == tag {
            clear(path)?;
            state["available_sha"] = Value::Null;
            state["release"] = Value::Null;
        }
        Ok(())
    })?;
    Ok(())
}
