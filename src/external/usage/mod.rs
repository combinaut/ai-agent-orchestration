mod icons;
use super::paths::ClaudePaths;
use crate::domain::usage::{self, Samples};
use serde_json::Value;
use std::{env, fs, io, path::Path, time::SystemTime};

fn now() -> f64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs_f64()
}

fn read(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn samples(root: &Path, time: f64) -> Samples {
    let mut samples = Samples::default();
    let entries = fs::read_dir(root.join("context-usage"));
    for entry in entries.into_iter().flatten().flatten() {
        let path = entry.path();
        if !entry.file_name().as_encoded_bytes().ends_with(b".usage") || !path.is_file() {
            continue;
        }
        let Some(at) = fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        else {
            continue;
        };
        let stamp = at.as_secs_f64();
        if !(0.0..=usage::FRESH).contains(&(time - stamp)) {
            continue;
        }
        if let Some(data) = read(&path) {
            samples.record(&data, stamp, time);
        }
    }
    samples
}

pub(crate) fn report(paths: &ClaudePaths) -> String {
    let time = now();
    let weekly = samples(paths.root(), time).weekly(time, jiff::tz::TimeZone::system());
    let ledger = match fs::read(paths.root().join("coordinator/usage-ledger.tsv")) {
        Ok(data) => usage::ledger(&String::from_utf8_lossy(&data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => "ledger: none yet".to_string(),
        Err(_) => "ledger: unreadable".to_string(),
    };
    format!("{weekly}\n{ledger}")
}

pub(crate) fn line(paths: &ClaudePaths, color: bool, icons: bool) -> Option<String> {
    let cache = match fs::read(paths.root().join("coordinator/usage-cache.json")) {
        Ok(data) => serde_json::from_slice(&data).unwrap_or_default(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => Value::Null,
    };
    let color = color && env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
    Some(usage::line(
        &cache,
        now(),
        color,
        icons && icons::enabled(paths),
    ))
}
mod probe;
mod rollouts;
mod watch;
pub(crate) use watch::watch;

impl usage::Quota {
    /// Resolves the global quota settings for the supplied cache.
    ///
    /// # Errors
    ///
    /// Returns the configuration error when settings are invalid.
    pub fn configured(cache: &Value) -> Result<Option<Self>, crate::SettingsError> {
        Ok(Self::new(cache, &super::settings::usage_values()?))
    }
}
mod collect;
