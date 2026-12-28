use super::{Command, command};
use std::{fs, path::Path};
fn settings(d: &Path) -> Command {
    let mut cmd = command(false);
    cmd.env("HOME", d).current_dir(d);
    cmd
}
fn repo(d: &Path) -> Command {
    let mut cmd = settings(d);
    cmd.arg("repo").arg(d);
    cmd
}
fn init(d: &Path) {
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", d)
            .current_dir(d)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn defaults_and_exports() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    let defaults = String::from_utf8(repo(d).output().unwrap().stdout).unwrap();
    assert_eq!(defaults.lines().count(), 11);
    assert!(defaults.contains("ORCH_BIG_REPO=0\n") && defaults.contains("ORCH_FOCUS_PATTERN=\n"));
    init(d);
    fs::write(
        d.join(".orchestration.toml"),
        "guard.big_repo=true\nfocus.pattern='shared'",
    )
    .unwrap();
    fs::write(
        d.join(".orchestration.local.toml"),
        "focus.pattern='personal'",
    )
    .unwrap();
    let sub = d.join("sub");
    fs::create_dir(&sub).unwrap();
    let mut cmd = repo(&sub);
    let local = String::from_utf8(cmd.output().unwrap().stdout).unwrap();
    assert!(local.contains("ORCH_BIG_REPO=1\n") && local.contains("ORCH_FOCUS_PATTERN=personal\n"));
    for name in defaults.lines().map(|l| l.split_once('=').unwrap().0) {
        cmd.env(name, format!("env-{name}"));
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 11);
    for line in text.lines() {
        let (name, value) = line.split_once('=').unwrap();
        assert_eq!(value, format!("env-{name}"));
    }
}
#[test]
fn global_values() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    let file = d.join("settings");
    fs::write(
        &file,
        "pr.author='me'\nrecycle.park_idle=true\nwatchers.path=['~/bin','/usr/bin']",
    )
    .unwrap();
    let out = settings(d).arg(file).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    for value in [
        "ORCH_PR_AUTHOR=me",
        "ORCH_PARK_IDLE=1",
        &format!("ORCH_PATH={}/bin:/usr/bin", d.display()),
    ] {
        assert!(text.lines().any(|l| l == value));
    }
    fs::create_dir(d.join(".claude")).unwrap();
    fs::write(d.join(".claude/orchestration.env"), "ORCH_PR_AUTHOR=me").unwrap();
    let out = settings(d).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("orch setup"));
}
#[test]
fn config_errors() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    init(d);
    let path = d.join(".orchestration.local.toml");
    for (text, problem) in [
        ("pr.nope=1", "pr.nope: unknown key"),
        ("heavy_slots.max='4'", "heavy_slots.max: must be an integer"),
        ("guard.big_repo=true", "guard.big_repo: is a repo setting"),
        ("[pr", "invalid TOML"),
    ] {
        fs::write(&path, text).unwrap();
        let out = settings(d).arg(&path).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(err.lines().count(), 1);
        assert!(err.starts_with(&format!("ERROR: {}: {problem}", path.display())));
    }
    fs::write(&path, "heavy_slots.max=2").unwrap();
    let out = repo(d).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains(".orchestration.local.toml: heavy_slots.max: is a global setting")
    );
}
#[test]
fn efforts() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    fs::write(d.join("file"), "pr.author='me'").unwrap();
    for args in [&["file"][..], &[]] {
        let mut cmd = settings(d);
        cmd.args(args);
        check_efforts(&mut cmd);
    }
}
fn check_efforts(cmd: &mut Command) {
    for name in [
        "ORCH_COORDINATOR_EFFORT",
        "ORCH_ARCHITECT_EFFORT",
        "ORCH_WORKER_EFFORT",
        "ORCH_REVIEWER_EFFORT",
        "ORCH_CODEX_SMART_REASONING_EFFORT",
    ] {
        let out = cmd.env(name, "high xhigh").output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&out.stderr).contains(name));
        assert!(cmd.env(name, "high").output().unwrap().status.success());
    }
}
#[path = "warnings.rs"]
mod warnings;

#[test]
fn missing_repository_names_the_path() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("nodir");
    let out = settings(home.path()).arg("repo").arg(dir).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("nodir"));
}
