use super::{Layout, PathBuf};

impl Layout {
    pub(crate) fn manifest(&self) -> PathBuf {
        self.orch.join("setup/links")
    }
    pub(crate) fn runtime_dirs(&self) -> [PathBuf; 4] {
        ["slots", "context-usage", "bindings", "watchers"].map(|p| self.orch.join("state").join(p))
    }

    pub(crate) fn claude(&self) -> PathBuf {
        self.home.join(".claude")
    }

    pub(crate) fn claude_settings(&self) -> PathBuf {
        self.claude_config
            .clone()
            .unwrap_or_else(|| self.claude())
            .join("settings.json")
    }
    pub(crate) fn plugin(&self) -> PathBuf {
        self.home
            .join(".gemini/config/plugins/ai-agent-orchestration")
    }
}
