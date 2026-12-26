use super::{herdr, log_override};
use crate::{
    domain::{open_work, open_work::owners, settings::Values},
    external::{
        open_work::{Local, statuses},
        paths::Paths,
        settings,
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{self, Write};
use std::{env, fs, fs::File, io::Read, path::Path, time::SystemTime};

const CACHE_TTL: f64 = 30.;
const CACHE_BYTES: u64 = 1024 * 1024;

pub(super) fn owners() -> Value {
    let Ok(values) = settings::values() else {
        return Value::Null;
    };
    if !matches!(values["ORCH_ENV"].as_str(), "" | "herdr") {
        return json!({});
    }
    let dir = match log_override() {
        Some(path) => path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(Path::to_owned),
        None => Paths::from_env()
            .ok()
            .map(|paths| paths.orch.state("pr-tabs")),
    };
    let Some(dir) = dir else {
        return discover(&values);
    };
    refresh(&dir, &values)
}

fn refresh(dir: &Path, values: &Values) -> Value {
    let key = cache_key(values);
    let file = dir.join("owners.json");
    if let Some(data) = cached(&file, &key) {
        return data;
    }
    if fs::create_dir_all(dir).is_err() {
        return discover(values);
    }
    let lock = refresh_lock(dir);
    let Ok(lock) = lock else {
        return discover(values);
    };
    if lock.try_lock().is_err() {
        return Value::Null;
    }
    if let Some(data) = cached(&file, &key) {
        return data;
    }
    let owners = discover(values);
    let bytes = serde_json::to_vec(&json!({"key": key, "time": now(), "owners": owners}));
    if let Ok(bytes) = bytes
        && bytes.len() as u64 <= CACHE_BYTES
        && save(dir, &file, &bytes).is_ok()
    {
        retire_old_files(dir);
    }
    owners
}

fn refresh_lock(dir: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("owners.lock"))
}

fn save(dir: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.persist(path)?;
    Ok(())
}

fn cache_key(values: &Values) -> String {
    let settings = json!([
        env::current_exe().ok(),
        env::current_exe()
            .ok()
            .and_then(|p| p.metadata().ok()?.modified().ok()),
        values,
        env::var("HERDR_BIN_PATH").ok(),
        env::var("HERDR_SOCKET_PATH").ok(),
        env::var("HOME").ok(),
        env::var("PATH").ok(),
    ]);
    hex::encode(&Sha256::digest(settings.to_string())[..10])
}

fn retire_old_files(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name
            .to_str()
            .and_then(|s| s.strip_prefix("owners-"))
            .and_then(|s| s.strip_suffix(".json"))
            .is_some_and(|s| {
                s.len() == 20
                    && s.bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub(super) fn read(path: &Path, limit: u64) -> Option<Value> {
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > limit {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn cached(path: &Path, key: &str) -> Option<Value> {
    let mut data = read(path, CACHE_BYTES)?;
    let age = now() - data["time"].as_f64()?;
    if data["key"] != key || !(0. ..CACHE_TTL).contains(&age) {
        return None;
    }
    let owners = data.get_mut("owners")?;
    (owners.is_null()
        || owners
            .as_object()
            .is_some_and(|map| map.values().all(Value::is_string)))
    .then(|| owners.take())
}

fn discover(values: &Values) -> Value {
    discover_owners(values).unwrap_or_default()
}

fn discover_owners(values: &Values) -> Option<Value> {
    let paths = Paths::from_env().ok()?;
    let client = herdr::Client::new(values);
    let git = Local(client.end);
    let work = open_work::load(&client, &git).ok()?;
    let branches = owners::branches(&work, &git).ok()?;
    let mut architects = owners::architects(&client).ok()?;
    let labels = work
        .workspaces
        .iter()
        .filter(|row| !row.label.is_empty())
        .map(|row| (&row.id, &row.label))
        .collect::<std::collections::HashMap<_, _>>();
    architects.names.retain(|_, id| labels.contains_key(id));
    let dir = crate::external::status_file::directory(
        paths.claude.root(),
        &values["ORCH_USER_TODO_STATUS_DIR"],
    );
    let statuses = statuses(&dir, &architects).ok()?;
    let mut merged = statuses
        .names
        .into_iter()
        .filter_map(|(key, id)| Some((key, (*labels.get(&id)?).clone())))
        .collect::<std::collections::BTreeMap<_, _>>();
    merged.extend(branches);
    Some(json!(merged))
}

pub(super) fn now() -> f64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs_f64()
}
