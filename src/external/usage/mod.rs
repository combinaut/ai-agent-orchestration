mod files;
mod icons;
use super::{now, paths::ClaudePaths};
use crate::domain::usage::{self, Samples};
use serde_json::Value;
use std::{
    env, io,
    path::{Path, PathBuf},
};

fn codex_home(home: &Path) -> PathBuf {
    env::var_os("CODEX_HOME")
        .filter(|s| !s.is_empty())
        .map_or_else(|| home.join(".codex"), PathBuf::from)
}

fn read(path: &Path) -> Option<Value> {
    let bytes = super::publish::read(path).ok()?;
    serde_json::from_str(&bytes).ok()
}

pub(crate) fn report(paths: &ClaudePaths) -> String {
    let time = now();
    let weekly =
        files::samples(paths.root(), time, &|| false).weekly(time, jiff::tz::TimeZone::system());
    let ledger = match files::ledger(paths.root()) {
        Ok(data) => usage::ledger(&String::from_utf8_lossy(&data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => "ledger: none yet".to_string(),
        Err(_) => "ledger: unreadable".to_string(),
    };
    format!("{weekly}\n{ledger}")
}

pub(crate) fn providers() -> Vec<crate::Provider> {
    super::settings::resolved().map_or_default(|v| crate::Provider::enabled(&v["ORCH_PROVIDERS"]))
}

pub(crate) fn line(paths: &super::paths::Paths, color: bool, icons: bool) -> Option<String> {
    let cache = match super::publish::read(&paths.claude.usage_dir().join("usage-cache.json")) {
        Ok(data) => serde_json::from_str(&data).unwrap_or_default(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => Value::Null,
    };
    let color = color && env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
    let enabled = providers();
    if enabled.is_empty() {
        return None;
    }
    Some(usage::line(
        &enabled,
        &cache,
        now(),
        color,
        icons && icons::enabled(paths),
    ))
}
mod probe;
pub(crate) use probe::output;
mod rollouts;
pub(crate) mod statusline;
mod watch;
pub(crate) use watch::watch;

impl usage::Quota {
    /// Resolves the global quota settings for the supplied cache.
    ///
    /// # Errors
    ///
    /// Returns the configuration error when settings are invalid.
    pub fn configured(cache: &Value) -> Result<Option<Self>, crate::SettingsError> {
        Ok(Self::new(cache, &super::settings::resolved()?))
    }
}
pub(crate) mod alert;
mod collect;
pub(crate) use collect::refresh;
mod workers;
pub(crate) use icons::enabled as icons;
pub(crate) use watch::enabled as auto_refresh;
#[cfg(feature = "remote")]
pub(crate) use workers::gemini as gemini_sensor;
pub(crate) use workers::{Worker, workers};
