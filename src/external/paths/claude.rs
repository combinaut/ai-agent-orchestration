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
        self.runtime_dir("usage", "usage-cache.json")
    }

    pub(crate) fn runtime_file(&self, path: PathBuf) -> PathBuf {
        let base = self.root.join("coordinator");
        let Ok(relative) = path.strip_prefix(base) else {
            return path;
        };
        let area = match relative.to_str() {
            Some(
                "user-todo.md"
                | "user-todo.state.json"
                | "user-todo-state.json"
                | "user-todo-state.lock",
            ) => "todo",
            Some("open-work.json") => "open-work",
            _ => return path,
        };
        self.runtime_dir(area, relative).join(relative)
    }

    fn runtime_dir(&self, area: &str, name: impl AsRef<Path>) -> PathBuf {
        let current = self.orch.join("state").join(area);
        let legacy = self.root.join("coordinator");
        if self.orch.join("setup/journal/complete").is_file()
            || self.orch != self.home().join(".orch")
            || current.join(name.as_ref()).exists()
            || legacy.join(name.as_ref()).is_symlink()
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
