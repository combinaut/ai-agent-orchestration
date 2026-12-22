use serde_json::{Value, json};
use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};
use tempfile::{Builder, TempDir};

pub(super) fn initialize() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"orch-usage","version":"1"}}})
}

pub(super) fn initialized() -> Value {
    json!({"jsonrpc":"2.0","method":"initialized"})
}

pub(super) fn limits() -> Value {
    json!({"jsonrpc":"2.0","id":2,"method":"account/rateLimits/read"})
}

pub(super) const GEMINI_ARGS: [&str; 4] = ["-p", "/usage", "--output-format", "json"];

pub(super) struct Gemini {
    pub(super) dir: TempDir,
    path: OsString,
    browser: PathBuf,
}

impl Gemini {
    pub(super) fn new(prefix: &str, target: &str, path: &OsStr) -> Option<Self> {
        let dir = Builder::new().prefix(prefix).tempdir().ok()?;
        for name in ["open", "xdg-open"] {
            std::os::unix::fs::symlink(target, dir.path().join(name)).ok()?;
        }
        let paths = std::iter::once(dir.path().to_path_buf()).chain(std::env::split_paths(path));
        let path = std::env::join_paths(paths).ok()?;
        let browser = dir.path().join("open");
        Some(Self { dir, path, browser })
    }

    pub(super) fn env(&self) -> [(&'static str, &OsStr); 3] {
        [
            ("PATH", &self.path),
            ("BROWSER", self.browser.as_os_str()),
            ("AGY_CLI_DISABLE_AUTO_UPDATE", OsStr::new("true")),
        ]
    }
}
