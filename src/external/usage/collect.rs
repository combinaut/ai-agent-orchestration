use super::{ClaudePaths, now, probe, read, rollouts, samples};
use crate::{Account, UsageSnapshot, domain::usage::Cache};
use jiff::{Timestamp, tz::TimeZone};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

fn save(dir: &Path, path: &Path, cache: &Cache) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    writeln!(file, "{}", cache.encode())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

pub(super) fn refresh(
    paths: &ClaudePaths,
    stop: &dyn Fn() -> bool,
    force: bool,
    account: Option<&mut Account>,
) -> io::Result<()> {
    if stop() {
        return Ok(());
    }
    let root = paths.root();
    let start = now();
    let dir = root.join("coordinator");
    fs::create_dir_all(&dir)?;
    let path = dir.join("usage-cache.json");
    let Some(_lock) = acquire(&path)? else {
        return Ok(());
    };
    let mut cache = Cache::parse(&read(&path).unwrap_or_default());
    cache.claude = samples(root, start).limits();
    let reply = probe::codex(stop, account);
    let observed = now();
    cache.codex(reply.as_ref(), observed, || {
        let home = env::var_os("CODEX_HOME")
            .filter(|v| !v.is_empty())
            .map_or_else(|| paths.home().join(".codex"), PathBuf::from);
        rollouts::recent(&home, observed, stop)
    });
    if (force || cache.due(start)) && !stop() {
        let report = probe::gemini(stop).unwrap_or_default();
        cache.gemini(&report, start, now());
    }
    if stop() {
        return Ok(());
    }
    save(&dir, &path, &cache)
}

fn config(home: &Path) -> Option<Value> {
    const MAX: u64 = 8 * 1024 * 1024;
    let path = home.join(".claude.json");
    if !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn cached(paths: &ClaudePaths) -> Value {
    read(&paths.root().join("coordinator/usage-cache.json")).unwrap_or_default()
}

impl UsageSnapshot {
    /// Loads saved readings without running providers.
    #[must_use]
    pub fn load(paths: &ClaudePaths) -> Self {
        let bytes = fs::read(paths.root().join("coordinator/usage-ledger.tsv")).ok();
        let ledger = bytes.as_deref().map(String::from_utf8_lossy);
        Self::saved(
            &cached(paths),
            &config(paths.home()).unwrap_or_default(),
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
        let mut profile = self.codex.clone();
        refresh(paths, stop, force, Some(&mut profile))?;
        if stop() {
            return Ok(());
        }
        let next = Self::load(paths);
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

fn acquire(path: &Path) -> io::Result<Option<fs::File>> {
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
