//! Offline release and Homebrew installations.
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

const DIRECT: &str = ".local/bin/orch";
const BREW: &str = "brew/Cellar/orch/1.0/bin/orch";
const CURL: &str = r#"
for url; do :; done
echo "$*" >> "$HOME/calls"
case "$url" in
  */releases/latest) printf '%s' '{"tag_name":"v99.0.0","body":"* change one\n- change two"}';;
  *.sha256) /usr/bin/shasum -a 256 "$HOME/download" || /usr/bin/sha256sum "$HOME/download";;
  */orch-*) /bin/cat "$HOME/download";;
  *) exit 1;;
esac"#;
const NEW: &str = r#"
case "$1" in
 --version) echo "orch 99.0.0";;
 setup) echo refreshed >> "$HOME/calls";;
 *) exit 1;;
esac"#;

struct Kit {
    dir: TempDir,
    exe: PathBuf,
}
fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
impl Kit {
    fn new(path: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(path);
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_orch"), &exe).unwrap();
        script(&dir.path().join("curl"), CURL);
        script(&dir.path().join("download"), NEW);
        Self { dir, exe }
    }
    fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn run(&self, action: &str, success: bool) -> Output {
        let out = Command::new(&self.exe)
            .env_clear()
            .env("HOME", self.dir.path())
            .env("PATH", self.dir.path())
            .args(["update", action])
            .output()
            .unwrap();
        assert_eq!(out.status.success(), success, "{out:?}");
        out
    }
    fn calls(&self) -> String {
        fs::read_to_string(self.file("calls")).unwrap()
    }
}

#[test]
fn direct_refreshes_after_verified_swap() {
    let kit = Kit::new(DIRECT);
    let old = kit.exe.metadata().unwrap().len();
    let check = kit.run("check", true);
    assert!(String::from_utf8_lossy(&check.stdout).contains("2 new changes"));
    let hook = kit.run("hook", true);
    let data: serde_json::Value = serde_json::from_slice(&hook.stdout).unwrap();
    assert_eq!(data["hookSpecificOutput"]["hookEventName"], "SessionStart");
    kit.run("apply", true);
    assert_eq!(
        kit.exe.with_extension("previous").metadata().unwrap().len(),
        old
    );
    let calls = kit.calls();
    assert!(calls.contains("--max-time 60 --max-filesize 16777216"));
    assert!(calls.ends_with("refreshed\n"));
}

#[test]
fn rollback_restores_executable() {
    let kit = Kit::new(DIRECT);
    script(&kit.file("download"), "exit 1");
    let out = kit.run("apply", false);
    assert!(String::from_utf8_lossy(&out.stderr).contains("Restored previous orch"));
    kit.run("check", true);
    assert!(!kit.calls().contains("refreshed"));
}

#[test]
fn checksum_failure_never_swaps() {
    let kit = Kit::new(DIRECT);
    script(&kit.file("curl"), &CURL.replace("/bin/cat", "echo"));
    let out = kit.run("apply", false);
    assert!(String::from_utf8_lossy(&out.stderr).contains("checksum mismatch"));
    assert!(!kit.exe.with_extension("previous").exists());
}

#[test]
fn brew_follows_new_link() {
    let kit = Kit::new(BREW);
    fs::create_dir(kit.file("brew/bin")).unwrap();
    script(
        &kit.file("brew-tool"),
        r#"echo "$*" >> "$HOME/calls"
    /bin/ln -s "$HOME/download" "$HOME/brew/bin/orch""#,
    );
    fs::rename(kit.file("brew-tool"), kit.file("brew/bin/brew")).unwrap();
    let out = Command::new(&kit.exe)
        .env_clear()
        .env("HOME", kit.dir.path())
        .env(
            "PATH",
            std::env::join_paths([kit.file("brew/bin"), kit.file("")]).unwrap(),
        )
        .args(["update", "apply"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(kit.calls().ends_with("upgrade orch\nrefreshed\n"));
    assert!(!kit.calls().contains("sha256"));
}

#[test]
fn unknown_does_nothing() {
    let kit = Kit::new("dev/orch");
    let out = kit.run("apply", false);
    assert!(String::from_utf8_lossy(&out.stderr).contains("Unknown"));
    assert!(!kit.file(".orch").exists());
    assert!(!kit.file("calls").exists());
}

#[test]
fn busy_lock_and_hook_failures() {
    let kit = Kit::new(DIRECT);
    fs::create_dir_all(kit.file(".orch/state")).unwrap();
    let lock = fs::File::create(kit.file(".orch/state/update.lock")).unwrap();
    lock.lock().unwrap();
    kit.run("apply", false);
    assert!(!kit.file("calls").exists());
    drop(lock);
    script(&kit.file("curl"), "exit 1");
    assert_eq!(kit.run("hook", true).stdout, Vec::<u8>::new());
    fs::create_dir(kit.file(".claude")).unwrap();
    fs::write(kit.file(".claude/orchestration.toml"), "[").unwrap();
    kit.run("hook", false);
}

#[path = "support/update_popup.rs"]
mod popup;
#[path = "support/terminal.rs"]
mod terminal;
