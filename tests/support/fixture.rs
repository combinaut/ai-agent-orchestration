use std::sync::{Condvar, Mutex};

static ACTIVE: Mutex<usize> = Mutex::new(0);
static AVAILABLE: Condvar = Condvar::new();

pub(super) struct Home(tempfile::TempDir);

impl Home {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut active = AVAILABLE
            .wait_while(ACTIVE.lock().unwrap(), |n| *n >= 2)
            .unwrap();
        *active += 1;
        Self(dir)
    }
    pub(super) fn path(&self) -> &std::path::Path {
        self.0.path()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        *ACTIVE.lock().unwrap() -= 1;
        AVAILABLE.notify_one();
    }
}

pub(super) fn origin(root: &std::path::Path) -> std::path::PathBuf {
    let dir = root.join("bin/origin.git");
    if !dir.exists() {
        let result = std::process::Command::new("git")
            .env_clear()
            .env("HOME", root)
            .env("PATH", "/usr/bin:/bin")
            .args([
                "clone",
                "--bare",
                "--shared",
                "--single-branch",
                "--no-tags",
                env!("CARGO_MANIFEST_DIR"),
            ])
            .arg(&dir)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    dir
}
