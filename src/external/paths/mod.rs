//! Paths for orchestration data and Claude-owned files.

mod claude;
mod orch;

use std::env;
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

pub use self::claude::ClaudePaths;
pub use self::orch::OrchPaths;

/// The resolved orchestration and Claude layouts.
#[derive(Debug)]
pub struct Paths {
    /// Paths under `ORCH_HOME` or `~/.orch`, with settings and slots overrides.
    pub orch: OrchPaths,
    /// Paths under `~/.claude`.
    pub claude: ClaudePaths,
}

/// The environment has no nonempty `HOME`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingHome;

impl fmt::Display for MissingHome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("HOME must be set to resolve orchestration and Claude paths")
    }
}

impl std::error::Error for MissingHome {}

impl Paths {
    /// Resolves both layouts from the environment without accessing the filesystem.
    ///
    /// Empty overrides use their defaults. Relative paths are preserved.
    ///
    /// # Errors
    ///
    /// Returns [`MissingHome`] when `HOME` is absent or empty.
    pub fn from_env() -> Result<Self, MissingHome> {
        Self::resolve(|name| env::var_os(name))
    }

    pub(crate) fn for_settings() -> Result<Self, MissingHome> {
        Self::resolve(|name| match name {
            "HOME" => match env::var_os(name) {
                Some(home) if home.is_empty() => Some("/".into()),
                home => home.or_else(|| env::home_dir().map(PathBuf::into_os_string)),
            },
            _ => env::var_os(name),
        })
    }

    fn migrated(&self, current: PathBuf, name: &str) -> PathBuf {
        let legacy = self.claude.root().join(name);
        let explicit = env::var_os("ORCH_HOME").is_some_and(|v| !v.is_empty());
        if explicit
            || current.exists()
            || self.orch.setup().join("journal/complete").exists()
            || legacy.is_symlink()
            || !legacy.is_file()
        {
            current
        } else {
            legacy
        }
    }

    pub(crate) fn quota(&self) -> PathBuf {
        self.migrated(
            self.orch.state("quota").join("quota-popup.json"),
            "coordinator/quota-popup.json",
        )
    }

    pub(crate) fn slot_dir(&self) -> PathBuf {
        let current = self.orch.heavy_slots();
        let old = self.claude.root().join("heavy-slots");
        let explicit = ["ORCH_HOME", "ORCH_HEAVY_SLOTS_DIR"]
            .iter()
            .any(|k| env::var_os(k).is_some_and(|v| !v.is_empty()));
        if !explicit
            && !current.exists()
            && !self.orch.setup().join("journal/complete").exists()
            && old.is_dir()
            && !old.is_symlink()
        {
            return old;
        }
        current.to_owned()
    }

    pub(crate) fn config(&self) -> PathBuf {
        let current = self.orch.settings().to_owned();
        if env::var_os("ORCH_CONFIG").is_some_and(|v| !v.is_empty()) {
            return current;
        }
        self.migrated(current, "orchestration.toml")
    }

    pub(crate) fn resolve(
        mut read: impl FnMut(&str) -> Option<OsString>,
    ) -> Result<Self, MissingHome> {
        let mut path = |name| {
            read(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let home = path("HOME").ok_or(MissingHome)?;
        let root = path("ORCH_HOME").unwrap_or_else(|| home.join(".orch"));
        Ok(Self {
            orch: OrchPaths::new(
                root.clone(),
                path("ORCH_CONFIG"),
                path("ORCH_HEAVY_SLOTS_DIR"),
            ),
            claude: ClaudePaths::new(home.join(".claude"), root),
        })
    }
}

#[cfg(test)]
mod tests;
