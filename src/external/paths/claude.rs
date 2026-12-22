use std::path::{Path, PathBuf};

/// Claude-owned paths under `~/.claude`.
#[derive(Debug)]
pub struct ClaudePaths {
    root: PathBuf,
    orch: PathBuf,
}

impl ClaudePaths {
    pub(super) fn new(root: PathBuf, orch: PathBuf) -> Self {
        Self { root, orch }
    }

    pub(crate) fn usage_dir(&self) -> PathBuf {
        let current = self.orch.join("state/usage");
        let legacy = self.root.join("coordinator");
        if self.orch.join("setup/journal/complete").is_file()
            || self.orch != self.home().join(".orch")
            || current.join("usage-cache.json").exists()
            || legacy.join("usage-cache.json").is_symlink()
        {
            return current;
        }
        legacy
    }

    /// The Claude root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn home(&self) -> &Path {
        self.root.parent().unwrap_or(Path::new("/"))
    }

    /// The skills directory.
    #[must_use]
    pub fn skills(&self) -> PathBuf {
        self.root.join("skills")
    }

    /// Claude's settings file.
    #[must_use]
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    /// Claude's user instructions file.
    #[must_use]
    pub fn instructions(&self) -> PathBuf {
        self.root.join("CLAUDE.md")
    }

    /// The rules directory.
    #[must_use]
    pub fn rules(&self) -> PathBuf {
        self.root.join("rules")
    }

    /// The sessions directory.
    #[must_use]
    pub fn sessions(&self) -> PathBuf {
        self.root.join("sessions")
    }

    /// The projects directory.
    #[must_use]
    pub fn projects(&self) -> PathBuf {
        self.root.join("projects")
    }
}
