//! Isolated Doctor CLI contracts.
#[path = "support/doctor/install.rs"]
mod install;
#[path = "support/doctor/layouts.rs"]
mod layouts;
use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
fn doctor(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
        .args(["doctor", "--json"]);
    cmd
}
fn fake(path: &Path, name: &str, body: &str) {
    let file = path.join(name);
    fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
}
#[test]
fn empty_home_matches_saved_doctor() {
    let dir = tempfile::tempdir().unwrap();
    let result = doctor(dir.path()).output().unwrap();
    let expected: Value = serde_json::from_str(include_str!("fixtures/doctor.json")).unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout).unwrap(),
        expected
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    assert_eq!(
        doctor(dir.path())
            .arg("--unknown")
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}
#[test]
fn enabled_checks_and_pending_updates() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fake(
        home,
        "herdr",
        r#"case "$*" in
 "agent list") test "$HERDR_SOCKET_PATH" = "local" && echo '{"result":{"agents":[{},{}]}}';;
 "--version") echo 'herdr 1.9.0';;
 "channel show") echo stable;;
 esac"#,
    );
    fake(home, "curl", r#"echo '{"version":"1.10.0"}'"#);
    let slots = home.join(".orch/state/slots");
    fs::create_dir_all(&slots).unwrap();
    fs::write(slots.join("stale"), "invalid").unwrap();
    let bindings = home.join(".orch/state/bindings");
    fs::create_dir_all(&bindings).unwrap();
    fs::write(bindings.join("architect-a.json"), "{}").unwrap();
    let out = doctor(home)
        .env("ORCH_HERDR_SOCKET", "local")
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    let checks = &data["checks"];
    assert_eq!(
        checks["Herdr"]["message"],
        "Reachable. 2 agents registered."
    );
    assert_eq!(checks["herdr version"]["command"][2], "--handoff");
    assert_eq!(checks["Heavy slots"]["ok"], false);
    assert_eq!(checks["Bindings"]["ok"], false);
}
#[test]
fn advice_is_explicit_and_redacted() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fake(
        home,
        "claude",
        r#"test "$1" = "-p" || exit 1
 printf '%s' "$*" > "$HOME/args"
 cat > "$HOME/input"
 echo suggestion"#,
    );
    let mut cmd = doctor(home);
    cmd.env("ORCH_CLAUDE_TIERS", "sonnet,opus")
        .env("ORCH_PR_AUTHOR", "secret-author")
        .arg("--advisor");
    let input = home.join("input");
    cmd.output().unwrap();
    assert!(!input.exists());
    let out = cmd.arg("--ai").output().unwrap();
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["checks"]["Ask AI"]["message"], "suggestion");
    let args = fs::read_to_string(home.join("args")).unwrap();
    assert!(args.contains("--model sonnet") && args.contains("--safe-mode"));
    let payload = fs::read_to_string(input).unwrap();
    assert!(!payload.contains("secret-author") && !payload.contains(home.to_str().unwrap()));
}
#[test]
fn advisor_can_report_success() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let cache = home.join(".claude/cache/model-catalog");
    fs::create_dir_all(&cache).unwrap();
    fs::write(
        cache.join("test-cc.json"),
        r#"{"catalog":{"config":{"models":[{"id":"claude-opus-5-6"}]}}}"#,
    )
    .unwrap();
    fake(
        home,
        "herdr",
        r#"if test "$1" = channel; then echo stable;else echo 1.2.3;fi"#,
    );
    fake_packages(home);
    let out = doctor(home)
        .env("ORCH_PROVIDERS", "claude")
        .arg("--advisor")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["exit_code"], 0);
    assert_eq!(data["checks"].as_object().unwrap().len(), 5);
}
fn fake_packages(home: &Path) {
    let root = home.join("Cellar");
    for tool in ["claude", "codex"] {
        let package = root.join(tool);
        fs::create_dir_all(&package).unwrap();
        fake(&package, tool, "echo 1.2.3");
        std::os::unix::fs::symlink(package.join(tool), home.join(tool)).unwrap();
    }
    fake(home, "brew", r#"echo "$HOME""#);
    fake(
        home,
        "curl",
        r#"echo '{"version":"1.2.3","versions":{"stable":"1.2.3"}}'"#,
    );
}
#[test]
fn batch_continues_after_failure() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fake(home, "first", "exit 3");
    fake(home, "second", "echo second finished");
    let mut file = tempfile::tempfile().unwrap();
    let plan = serde_json::json!([
        [home.join("first"), "update"],
        [home.join("second"), "update"]
    ]);
    serde_json::to_writer(&file, &plan).unwrap();
    std::io::Seek::rewind(&mut file).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home)
        .arg("doctor-batch")
        .stdin(file)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let log = String::from_utf8(out.stdout).unwrap();
    assert!(
        log.contains("[exit 3]") && log.contains("second finished\n[exit 0]"),
        "{log}"
    );
}
#[test]
fn inherited_tier_stays_unset() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    fs::create_dir(root.join(".codex")).unwrap();
    fs::create_dir(root.join(".orch")).unwrap();
    fs::write(
        root.join(".orch/settings.toml"),
        "[models]\ncodex_worker='gpt-1-small'",
    )
    .unwrap();
    fs::write(root.join(".codex/models_cache.json"),r#"{"models":[{"slug":"gpt-1-small","visibility":"list","upgrade":{"model":"gpt-2-small"}},{"slug":"gpt-2-small","visibility":"list"},{"slug":"gpt-9-small","visibility":"hide"}]}"#).unwrap();
    let result = doctor(root).output().unwrap();
    let data: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(data["checks"]["Settings"]["ok"], true);
    let changes = data["checks"]["codex models"]["changes"]
        .as_array()
        .unwrap();
    assert!(
        !data["checks"]["codex models"]["message"]
            .as_str()
            .unwrap()
            .contains("effort")
    );
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["key"], "models.codex_worker");
    assert_eq!(changes[0]["model"], "gpt-2-small");
}

#[path = "support/doctor/slots.rs"]
mod slots;
