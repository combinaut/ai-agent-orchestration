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
#[path = "support/release_scripts.rs"]
mod scripts;
use scripts::{CURL, NEW};

struct Kit {
    dir: TempDir,
    exe: PathBuf,
}
fn copy_executable(source: &Path, target: &Path) {
    // The writer runs in a child so concurrent forks cannot inherit a writable executable.
    let status = Command::new("/bin/cp")
        .args([source, target])
        .status()
        .unwrap();
    assert!(status.success());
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
        copy_executable(Path::new(env!("CARGO_BIN_EXE_orch")), &exe);
        script(&dir.path().join("curl"), CURL);
        script(&dir.path().join("download"), NEW);
        Self { dir, exe }
    }
    fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn run(&self, action: &str, success: bool) -> Output {
        let out = self.command(action).output().unwrap();
        assert_eq!(out.status.success(), success, "{out:?}");
        out
    }
    fn command(&self, action: &str) -> Command {
        let mut command = Command::new(&self.exe);
        command
            .env_clear()
            .env("HOME", self.dir.path())
            .env("PATH", self.dir.path())
            .args(["update", action]);
        command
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
    let check_text = String::from_utf8_lossy(&check.stdout);
    assert!(check_text.contains("→ 99.0.0"), "{check_text}");
    assert!(
        check_text.contains("• change one\n• change two"),
        "{check_text}"
    );
    let hook = kit.run("hook", true);
    let data: serde_json::Value = serde_json::from_slice(&hook.stdout).unwrap();
    assert_eq!(data["hookSpecificOutput"]["hookEventName"], "SessionStart");
    let bytes = 16 * 1024 * 1024 + 1;
    let download = kit.file("download");
    let file = fs::File::options().write(true).open(download).unwrap();
    file.set_len(bytes).unwrap();
    kit.run("apply", true);
    assert_eq!(kit.exe.metadata().unwrap().len(), bytes);
    assert_eq!(
        kit.exe.with_extension("previous").metadata().unwrap().len(),
        old
    );
    assert!(!kit.exe.with_file_name(".orch.previous.owner").exists());
    let calls = kit.calls();
    assert!(calls.contains("--speed-time 60 --max-filesize 209715200"));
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
fn invalid_download_never_swaps() {
    let oversized = "printf x | /bin/dd bs=1 seek=209715200";
    for (command, error) in [
        ("echo", "checksum mismatch"),
        (oversized, "Invalid download size"),
    ] {
        let kit = Kit::new(DIRECT);
        let fake = CURL.replace(r#"/bin/cat "$HOME/download""#, command);
        script(&kit.file("curl"), &fake);
        let out = kit.run("apply", false);
        assert!(String::from_utf8_lossy(&out.stderr).contains(error));
        assert!(!kit.exe.with_extension("previous").exists());
    }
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
    fs::create_dir_all(kit.file(".claude")).unwrap();
    fs::write(kit.file(".claude/orchestration.toml"), "[").unwrap();
    kit.run("hook", false);
}

#[path = "support/update_brew.rs"]
mod brew;
#[path = "support/update_cache.rs"]
mod cache;
#[path = "support/update_job.rs"]
mod job;
#[path = "support/update_popup.rs"]
mod popup;
#[path = "support/terminal.rs"]
mod terminal;
#[test]
fn hook_rejects_invalid_config_before_fetch() {
    let kit = Kit::new(DIRECT);
    let file = kit.file("bad.toml");
    let check = |path: &Path| {
        let out = kit
            .command("hook")
            .env("ORCH_CONFIG", path)
            .output()
            .unwrap();
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(path.to_str().unwrap()),
            "{out:?}"
        );
        assert!(!kit.file("calls").exists());
    };
    check(&file);
    check(kit.dir.path());
    fs::write(&file, "guard.big_repo=true").unwrap();
    check(&file);
}

#[path = "support/update_backup.rs"]
mod backup;
#[path = "support/update_contention.rs"]
mod contention;
#[path = "support/update_outlive.rs"]
mod outlive;
#[path = "support/update_transfer.rs"]
mod transfer;

#[test]
fn update_check_explains_interrupted_phone_shutdown() {
    let kit = Kit::new(DIRECT);
    let state = kit.file(".orch/state/remote");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("update-paused.json"), "{}").unwrap();
    let check = kit.run("check", true);
    let output = String::from_utf8_lossy(&check.stdout);
    assert!(output.contains("remote app is off because of an update"));
    assert!(output.contains("orch remote on"));
}
