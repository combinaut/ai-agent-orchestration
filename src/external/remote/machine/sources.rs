use super::super::reading::{bytes, heartbeat_at};
use super::{Paths, Provider, UsageSnapshot, Values, WatcherHealth};
use crate::{
    Window,
    domain::{doctor::late_watchers, settings::avoidance},
    external::watch::balance,
};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(serde::Deserialize)]
struct Cache {
    limits: BTreeMap<String, Vec<Window>>,
}

#[allow(clippy::cast_precision_loss)]
pub(super) fn usage(path: &Path, now: u64) -> Option<UsageSnapshot> {
    let mut cache: Cache = serde_json::from_slice(&bytes(path, 4 * 1024 * 1024).ok()?).ok()?;
    let mut limits = BTreeMap::new();
    for provider in Provider::ALL {
        let Some(rows) = cache.limits.remove(provider.name()) else {
            continue;
        };
        if rows.len() > 512 || rows.iter().any(|w| !valid(w)) {
            return None;
        }
        limits.insert(provider, rows);
    }
    (!limits.is_empty()).then(|| UsageSnapshot::overview(limits, now as f64))
}

fn valid(w: &Window) -> bool {
    !w.label.is_empty()
        && w.used.is_none_or(|v| (0.0..=100.).contains(&v))
        && w.duration.is_none_or(|v| v > 0.)
        && w.reset.is_none_or(|v| v > 0. && v < 253_402_300_799.)
        && (w.used.is_none() || w.observed.is_some_and(|v| v > 0. && v < 253_402_300_799.))
}

#[allow(clippy::cast_precision_loss)]
pub(super) fn avoided(dir: &Path, providers: &[Provider], now: u64) -> Vec<(Provider, f64)> {
    let Some(state) = bytes(&dir.join("quota-alert.json"), 4 * 1024 * 1024)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
    else {
        return vec![];
    };
    providers
        .iter()
        .filter_map(|&p| Some((p, avoidance(&state, p.name(), now as f64)?)))
        .collect()
}

pub(super) fn slots(dir: &Path) -> Option<Vec<String>> {
    let mut names = vec![];
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(names),
        Err(_) => return None,
    };
    for (i, entry) in entries.enumerate() {
        if i >= 4096 {
            return None;
        }
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        if name.starts_with('.') || entry.file_type().ok()?.is_dir() {
            continue;
        }
        let text = String::from_utf8(bytes(&entry.path(), 65536).ok()?).ok()?;
        if balance::live_pid(&text).ok()? {
            names.push(name);
        }
    }
    names.sort();
    Some(names)
}

#[allow(clippy::cast_precision_loss)]
pub(super) fn watchers(paths: &Paths, values: &Values, now: u64) -> WatcherHealth {
    if values
        .get("ORCH_WATCHERS_SERVICE")
        .is_some_and(|s| s == "0")
    {
        return WatcherHealth::Disabled;
    }
    let dir = paths.orch.state("watchers");
    let author = values.get("ORCH_PR_AUTHOR").is_some_and(|s| !s.is_empty());
    let seen = std::cell::Cell::new(false);
    let late = late_watchers(author, |name| {
        let path = dir.join(format!("{name}.heartbeat"));
        if !matches!(path.try_exists(), Ok(false)) {
            seen.set(true);
        }
        Some((now - heartbeat_at(&path, now)?) as f64)
    });
    if !seen.get() {
        return WatcherHealth::Unavailable;
    }
    if late.is_empty() {
        return WatcherHealth::Fresh;
    }
    WatcherHealth::Stale(late.into_iter().map(str::to_owned).collect())
}
