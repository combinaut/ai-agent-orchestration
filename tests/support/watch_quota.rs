use super::*;
#[test]
fn quota_reopens_after_unclaimed_popup_exits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    setup_quota(root);
    fs::write(root.join("retry"), "").unwrap();
    let record = quota_record(root);
    let path = root.join(".orch/state/quota/quota-popup.json");
    for _ in 0..2 {
        let lease = fs::File::create(root.join("lease")).unwrap();
        lease.lock().unwrap();
        let out = poll_quota(root, &record);
        assert!(out.status.success(), "{out:?}");
        drop(lease);
        let mut state: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        state["checked_at"] = 0.into();
        state["active"]["socket"]["at"] = 0.into();
        fs::write(&path, state.to_string()).unwrap();
    }
    assert_eq!(
        fs::read_to_string(root.join("calls"))
            .unwrap()
            .lines()
            .count(),
        2
    );
}

fn quota_record(root: &Path) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(b"socket");
    let key = u64::from_be_bytes(hash[..8].try_into().unwrap());
    root.join(format!("quota-popup-{key:016x}.json"))
}

#[test]
fn quota_retries_failed_open_and_deduplicates_success() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    setup_quota(root);
    let record = quota_record(root);
    let live = fs::File::create(root.join("lease")).unwrap();
    live.lock().unwrap();
    let path = root.join(".orch/state/quota/quota-popup.json");
    for attempt in 0..3 {
        let out = poll_quota(root, &record);
        assert!(out.status.success(), "{out:?}");
        let mut state: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            state["active"]["socket"].is_object(),
            attempt > 0,
            "{out:?}"
        );
        state["checked_at"] = 0.into();
        fs::write(&path, state.to_string()).unwrap();
        fs::write(root.join("retry"), "").unwrap();
        if attempt == 1 {
            fs::remove_file(&record).unwrap();
        }
    }
    let calls = fs::read_to_string(root.join("calls")).unwrap();
    assert_eq!(calls.lines().count(), 2);
}

fn setup_quota(root: &Path) {
    let samples = root.join(".claude/context-usage");
    fs::create_dir_all(&samples).unwrap();
    let reset = jiff::Timestamp::now().as_second() + 300_000;
    fs::write(
        samples.join("test.usage"),
        format!(r#"{{"seven_day_pct":90,"seven_day_resets_at":{reset}}}"#),
    )
    .unwrap();
    fs::create_dir_all(root.join(".claude/coordinator")).unwrap();
    let script = root.join("herdr");
    fs::write(
        &script,
        r#"#!/bin/sh
echo "$*" >> "$HOME/calls"
test -f "$HOME/retry" || exit 1
/bin/mv "$HOME/lease" "$LIVE"
echo "{\"token\":\"${9#*=}\"}" > "$RECORD"
"#,
    )
    .unwrap();
    fs::set_permissions(script, fs::Permissions::from_mode(0o700)).unwrap();
}

fn poll_quota(root: &Path, record: &Path) -> std::process::Output {
    watch(root, "answers")
        .env("HERDR_ENV", "1")
        .env("HERDR_SOCKET_PATH", "socket")
        .env("HERDR_PLUGIN_STATE_DIR", root)
        .env("RECORD", record)
        .env("LIVE", record.with_extension("live"))
        .env("ORCH_HERDR_QUOTA_POPUP", "1")
        .output()
        .unwrap()
}
