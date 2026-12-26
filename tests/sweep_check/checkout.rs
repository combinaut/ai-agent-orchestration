use serde_json::json;
use std::{fs, path::Path, process::Command};

fn command(root: &Path, bin: &str) -> Command {
    let mut cmd = Command::new(bin);
    cmd.current_dir(root)
        .env("HOME", root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("CLAUDE_CONFIG_DIR", root)
        .env("CODEX_HOME", root)
        .env("AGY_HOME", root)
        .env("AGY_CONVERSATIONS_DIR", root);
    for (key, _) in std::env::vars_os() {
        if matches!(
            key.to_str(),
            Some(
                "GIT_DIR"
                    | "GIT_WORK_TREE"
                    | "GIT_INDEX_FILE"
                    | "GIT_COMMON_DIR"
                    | "GIT_CONFIG_COUNT"
                    | "GIT_CONFIG_PARAMETERS"
                    | "GIT_OBJECT_DIRECTORY"
            )
        ) {
            cmd.env_remove(key);
        }
    }
    cmd
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = command(root, "git")
        .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out.stderr);
    String::from_utf8(out.stdout).unwrap().trim().into()
}

pub(super) struct Checkout {
    pub(super) dir: tempfile::TempDir,
    pub(super) head: String,
    pub(super) swept: String,
    pub(super) base: String,
}

impl Checkout {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        for name in ["base", "swept", "later"] {
            git(root, &["commit", "--allow-empty", "-qm", name]);
        }
        let history = git(root, &["rev-list", "HEAD"]);
        let mut shas = history.lines().map(String::from);
        Self {
            dir,
            head: shas.next().unwrap(),
            swept: shas.next().unwrap(),
            base: shas.next().unwrap(),
        }
    }

    pub(super) fn put(&self, path: &str, value: &serde_json::Value) {
        let file = self.dir.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, value.to_string()).unwrap();
    }

    pub(super) fn record(&self, ids: &[&str]) {
        self.put(
            "record",
            &json!({"head":self.swept,"base":self.base,"validator_ids":ids,"findings":ids.len()}),
        );
    }

    pub(super) fn brief(&self) -> String {
        format!("finalize-sweep validator {}\nsession: worker", self.swept)
    }

    pub(super) fn claude(&self, project: &str, id: &str) {
        self.put(
            &format!("{project}/worker/subagents/agent-{id}.jsonl"),
            &json!({"type":"user","message":{"content":self.brief()}}),
        );
    }

    pub(super) fn checker(&self) -> Command {
        let mut cmd = command(self.dir.path(), env!("CARGO_BIN_EXE_orch"));
        cmd.args(["sweep", "check", "--record", "record"]);
        cmd
    }

    pub(super) fn check(&self) -> Command {
        let mut cmd = self.checker();
        cmd.args(["--head", &self.head, "--session", "worker"]);
        cmd
    }
}

pub(super) fn usage_error(cmd: &mut Command, command: &str, argument: &str) {
    let out = cmd.output().unwrap();
    let error = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(1), "{cmd:?}: {error}");
    assert_eq!(out.stdout, b"");
    let (diagnostic, usage) = error.split_once("\nUsage: ").unwrap();
    assert!(diagnostic.starts_with("error: "), "{error}");
    assert!(diagnostic.contains(argument), "{error}");
    assert!(usage.starts_with(&format!("{command} ")), "{error}");
}

pub(super) fn run(cmd: &mut Command, status: i32) -> String {
    let out = cmd.output().unwrap();
    let error = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(status), "{cmd:?}: {error}");
    assert_eq!(error.lines().count(), usize::from(status != 0));
    if status == 0 {
        String::from_utf8(out.stdout).unwrap()
    } else {
        assert!(error.starts_with("ERROR: "), "{error}");
        error
    }
}

pub(super) fn refuses(cmd: &mut Command, reason: &str) {
    let error = run(cmd, 1);
    assert!(error.contains(reason), "{error} lacks {reason}");
}
