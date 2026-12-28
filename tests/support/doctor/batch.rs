use super::*;
#[test]
fn batch_continues_after_failure() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    noisy_failure(home);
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
    check_events(home);
    let log = String::from_utf8(out.stdout).unwrap();
    assert!(log.len() > 32768);
    assert!(log.find("second finished").unwrap() < log.find("handoff finished").unwrap());
    assert!(
        log.contains("[exit 3]") && log.contains("second finished\n[exit 0]"),
        "{log}"
    );
}

fn noisy_failure(home: &Path) {
    fake(
        home,
        "first",
        r#"echo "Completed $HOME/first update"
        /usr/bin/head -c 45000 /dev/zero
        echo
        exit 3"#,
    );
}

fn check_events(home: &Path) {
    let status = fs::read_to_string(home.join(".local/state/orch-doctor/updates.status")).unwrap();
    let events = status
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        events,
        vec![
            serde_json::json!({"index":1,"event":"started"}),
            serde_json::json!({"index":1,"event":{"failed":{"reason":"exit 3"}}}),
            serde_json::json!({"index":2,"event":"started"}),
            serde_json::json!({"index":2,"event":"completed"}),
            serde_json::json!({"index":0,"event":"started"}),
            serde_json::json!({"index":0,"event":"completed"}),
        ]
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

#[path = "batch/worktrees.rs"]
mod worktrees;
