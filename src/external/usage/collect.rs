use super::{ClaudePaths, files, now, probe, read, rollouts};
use crate::{Account, Provider, UsageSnapshot, domain::usage::Cache};
use jiff::{Timestamp, tz::TimeZone};
use serde_json::Value;
use std::{fs, io, path::Path};

fn save(dir: &Path, path: &Path, cache: &Cache) -> io::Result<()> {
    crate::external::publish::replace_synced(dir, path, format!("{}\n", cache.encode()).as_bytes())
}

pub(crate) fn refresh(paths: &ClaudePaths, stop: &dyn Fn() -> bool) -> io::Result<()> {
    refresh_for(&super::providers(), paths, stop, false, None)
}

fn refresh_for(
    enabled: &[Provider],
    paths: &ClaudePaths,
    stop: &dyn Fn() -> bool,
    force: bool,
    account: Option<&mut Account>,
) -> io::Result<()> {
    if stop() || enabled.is_empty() {
        return Ok(());
    }
    let start = now();
    let dir = paths.usage_dir();
    fs::create_dir_all(&dir)?;
    let path = dir.join("usage-cache.json");
    let Some(_lock) = acquire(&path)? else {
        return Ok(());
    };
    let mut cache = Cache::parse(&read(&path).unwrap_or_default());
    if enabled.contains(&Provider::Claude) {
        cache.claude = files::samples(paths.root(), start, stop).limits();
    }
    if enabled.contains(&Provider::Codex) {
        let reply = probe::codex(stop, account);
        let observed = now();
        cache.codex(reply.as_ref(), observed, || {
            let home = super::codex_home(paths.home());
            rollouts::recent(&home, observed, stop)
        });
    }
    if enabled.contains(&Provider::Gemini) && (force || cache.due(start)) && !stop() {
        let report = probe::gemini(stop).unwrap_or_default();
        cache.gemini(&report, start, now());
    }
    if stop() {
        return Ok(());
    }
    save(&dir, &path, &cache)
}

fn config(home: &Path) -> Option<Value> {
    let path = home.join(".claude.json");
    if !path.is_file() {
        return None;
    }
    files::bounded_json(&path, files::MAX_BYTES)
}

fn cached(paths: &ClaudePaths) -> Value {
    read(&paths.usage_dir().join("usage-cache.json")).unwrap_or_default()
}

impl UsageSnapshot {
    /// Loads saved readings without running providers.
    #[must_use]
    pub fn load(paths: &ClaudePaths) -> Self {
        Self::load_for(paths, &super::providers())
    }

    pub(crate) fn load_for(paths: &ClaudePaths, enabled: &[Provider]) -> Self {
        let claude = enabled.contains(&Provider::Claude);
        let bytes = claude.then(|| files::ledger(paths.root()).ok()).flatten();
        let ledger = bytes.as_deref().map(String::from_utf8_lossy);
        Self::saved(
            &cached(paths),
            &claude
                .then(|| config(paths.home()))
                .flatten()
                .unwrap_or_default(),
            ledger.as_deref(),
            Timestamp::now(),
            TimeZone::system(),
        )
    }

    /// Refreshes the provider cache and private account details.
    ///
    /// # Errors
    ///
    /// Reports failures to publish the shared cache.
    pub fn collect(
        &mut self,
        paths: &ClaudePaths,
        force: bool,
        stop: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        self.collect_for(paths, &super::providers(), force, stop)
    }

    pub(crate) fn collect_for(
        &mut self,
        paths: &ClaudePaths,
        enabled: &[Provider],
        force: bool,
        stop: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let mut profile = self.codex.clone();
        refresh_for(enabled, paths, stop, force, Some(&mut profile))?;
        if stop() {
            return Ok(());
        }
        let next = Self::load_for(paths, enabled);
        self.merge(next);
        self.codex = profile;
        Ok(())
    }

    /// Reports whether automatic collection includes Gemini.
    #[must_use]
    pub fn gemini_due(paths: &ClaudePaths) -> bool {
        Cache::parse(&cached(paths)).due(now())
    }
}

pub(super) fn acquire(path: &Path) -> io::Result<Option<fs::File>> {
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path.with_extension("lock"))?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e),
    }
}
