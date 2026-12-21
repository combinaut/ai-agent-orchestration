use std::sync::{Condvar, Mutex};

static ACTIVE: Mutex<usize> = Mutex::new(0);
static AVAILABLE: Condvar = Condvar::new();

pub(super) struct Home(tempfile::TempDir);

impl Home {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut active = AVAILABLE
            .wait_while(ACTIVE.lock().unwrap(), |n| *n >= 4)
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

fn git(home: &std::path::Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("git");
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .current_dir(env!("CARGO_MANIFEST_DIR"));
    cmd
}

pub(super) fn origin(root: &std::path::Path) -> std::path::PathBuf {
    let dir = root.join("bin/origin.git");
    if dir.exists() {
        return dir;
    }
    let files = git(root)
        .args([
            "ls-files",
            "-z",
            "--",
            ".",
            ":!src",
            ":!tests",
            ":!docs",
            ":!scripts",
        ])
        .output()
        .unwrap();
    assert!(files.status.success());
    let paths = root.join("bin/paths");
    std::fs::write(&paths, files.stdout).unwrap();
    let init = git(root)
        .args(["init", "--bare", "-q", "-b", "fixture"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");
    seed(root, &dir, &paths);
    dir
}

fn seed(root: &std::path::Path, dir: &std::path::Path, paths: &std::path::Path) {
    for args in [
        &["add", "-f", "--pathspec-file-nul", "--pathspec-from-file"][..],
        &[
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "fixture",
        ],
        &["repack", "-ad"],
    ] {
        let mut cmd = git(root);
        cmd.env("GIT_DIR", dir)
            .env("GIT_WORK_TREE", env!("CARGO_MANIFEST_DIR"))
            .args(args);
        if args[0] == "add" {
            cmd.arg(paths);
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }
}
