use std::path::{Path, PathBuf};

/// Claude-owned paths under `~/.claude`.
#[derive(Debug)]
pub struct ClaudePaths {
    root: PathBuf,
}

impl ClaudePaths {
    pub(super) fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// The Claude root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn orchestration(&self) -> PathBuf {
        self.root.join("orchestration.toml")
    }

    pub(crate) fn quota(&self) -> PathBuf {
        self.root.join("coordinator/quota-popup.json")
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
