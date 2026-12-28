use super::*;
#[test]
fn batch_continues_after_failure() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fake(home, "first", "exit 3");
    fake(home, "herdr", "echo handoff finished");
    fake(home, "second", "echo second finished");
    let mut file = tempfile::tempfile().unwrap();
    let plan = serde_json::json!([
        [home.join("herdr"), "update", "--handoff"],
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
    assert!(log.find("second finished").unwrap() < log.find("handoff finished").unwrap());
    assert!(
        log.contains("[exit 3]") && log.contains("second finished\n[exit 0]"),
        "{log}"
    );
}

#[test]
fn stale_codex_cache_uses_cli_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join(".codex")).unwrap();
    fs::create_dir_all(home.join(".orch")).unwrap();
    fs::write(
        home.join(".orch/settings.toml"),
        "[models]\ncodex_worker='gpt-1-small'",
    )
    .unwrap();
    fs::write(
        home.join(".codex/models_cache.json"),
        r#"{"client_version":"1.0.0","models":[]}"#,
    )
    .unwrap();
    fake(
        home,
        "codex",
        r#"case "$*" in
        --version) echo 'codex 2.0.0';;
        'debug models') echo '{"models":[{"slug":"gpt-2-small","visibility":"list"}]}';;
        *) exit 1;;
    esac"#,
    );
    let out = doctor(home).arg("--advisor").output().unwrap();
    let checks: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        checks["checks"]["codex models"]["changes"][0]["model"],
        "gpt-2-small"
    );
}

#[test]
fn slot_prune_preserves_live_and_invalid_records() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let slots = home.join(".orch/state/slots");
    fs::create_dir_all(&slots).unwrap();
    fs::write(slots.join("live"), std::process::id().to_string()).unwrap();
    fs::write(slots.join("stale"), "2147483647").unwrap();
    fs::write(slots.join("invalid"), "invalid").unwrap();
    let mut plan = tempfile::tempfile().unwrap();
    serde_json::to_writer(&plan, &serde_json::json!([["prune-slots"]])).unwrap();
    std::io::Seek::rewind(&mut plan).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home)
        .arg("doctor-batch")
        .stdin(plan)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(!slots.join("stale").exists());
    assert!(slots.join("live").exists() && slots.join("invalid").exists());
}

#[test]
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn disconnected_drive_blocks_the_entire_clone_at_preview_and_execution() {
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let clone = home.join("clone");
    fs::create_dir(&clone).unwrap();
    let (missing, listing) = offline_clone(home, &clone);
    let output = doctor(home)
        .env("ORCH_INSTALL_DIR", &clone)
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    let message = data["checks"]["Worktrees"]["message"].as_str().unwrap();
    assert!(
        message.contains(&missing) && message.contains("Connect the drive"),
        "{message}"
    );
    assert!(!message.contains("Prune "), "{message}");
    let fingerprint = hex::encode(Sha256::digest(listing));
    let mut plan = tempfile::tempfile().unwrap();
    serde_json::to_writer(&plan, &serde_json::json!([["prune", clone, fingerprint]])).unwrap();
    std::io::Seek::rewind(&mut plan).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("ORCH_INSTALL_DIR", &clone)
        .arg("doctor-batch")
        .stdin(plan)
        .output()
        .unwrap();
    assert!(!output.status.success() && !home.join("pruned").exists());
    let log = String::from_utf8(output.stdout).unwrap();
    assert!(log.contains("Connect the drive"), "{log}");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn offline_clone(home: &Path, clone: &Path) -> (String, String) {
    let state = home.join(".orch/state/open-work");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("open-work.json"),
        serde_json::json!({"clones":[clone]}).to_string(),
    )
    .unwrap();
    let drive = if cfg!(target_os = "macos") {
        "/Volumes"
    } else {
        "/mnt"
    };
    let missing = format!("{drive}/orch-test-disconnected-drive/repo");
    let listing = format!(
        "worktree {}\0prunable\0\0worktree {missing}\0prunable\0\0",
        home.join("deleted").display()
    );
    fs::write(home.join("listing"), &listing).unwrap();
    fake(
        home,
        "git",
        r#"case "$*" in
    *"worktree list"*) /bin/cat "$HOME/listing";;
    *"worktree prune"*) /usr/bin/touch "$HOME/pruned";;
    *) exit 1;;
    esac"#,
    );
    (missing, listing)
}
