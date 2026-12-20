use std::path::{Path, PathBuf};

/// The orchestration layout rooted at `ORCH_HOME` or `~/.orch`.
#[derive(Debug)]
pub struct OrchPaths {
    root: PathBuf,
    settings: PathBuf,
    heavy_slots: PathBuf,
}

impl OrchPaths {
    pub(super) fn new(
        root: PathBuf,
        settings: Option<PathBuf>,
        heavy_slots: Option<PathBuf>,
    ) -> Self {
        let settings = settings.unwrap_or_else(|| root.join("settings.toml"));
        let heavy_slots = heavy_slots.unwrap_or_else(|| root.join("state/slots"));
        Self {
            root,
            settings,
            heavy_slots,
        }
    }

    /// The orchestration root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The settings file selected by `ORCH_CONFIG`, defaulting to `settings.toml`.
    #[must_use]
    pub fn settings(&self) -> &Path {
        &self.settings
    }

    /// The directory selected by `ORCH_HEAVY_SLOTS_DIR`, defaulting to `state/slots`.
    #[must_use]
    pub fn heavy_slots(&self) -> &Path {
        &self.heavy_slots
    }

    /// The repository settings snippets directory.
    #[must_use]
    pub fn repo_snippets(&self) -> PathBuf {
        self.root.join("repo-snippets")
    }

    /// The status directory.
    #[must_use]
    pub fn status(&self) -> PathBuf {
        self.root.join("status")
    }

    /// The notes directory.
    #[must_use]
    pub fn notes(&self) -> PathBuf {
        self.root.join("notes")
    }

    /// The directory containing initiative reports.
    #[must_use]
    pub fn reports(&self) -> PathBuf {
        self.root.join("reports")
    }

    /// The directory for the given job's state. Pass a single directory name.
    #[must_use]
    pub fn state(&self, job: &str) -> PathBuf {
        self.root.join("state").join(job)
    }

    /// The directory for the given job's logs. Pass a single directory name.
    #[must_use]
    pub fn logs(&self, job: &str) -> PathBuf {
        self.root.join("logs").join(job)
    }

    /// The directory containing versioned releases.
    #[must_use]
    pub fn releases(&self) -> PathBuf {
        self.root.join("releases")
    }

    /// The directory containing setup records and backups.
    #[must_use]
    pub fn setup(&self) -> PathBuf {
        self.root.join("setup")
    }
}
