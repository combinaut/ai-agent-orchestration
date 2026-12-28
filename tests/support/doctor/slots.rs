use super::*;
#[test]
fn configured_slot_directory_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    for name in ["herdr", "gh", "curl", "launchctl"] {
        fake(home, name, "exit 1");
    }
    fs::create_dir_all(home.join(".orch")).unwrap();
    fs::create_dir_all(home.join("slots")).unwrap();
    fs::write(
        home.join(".orch/settings.toml"),
        "[heavy_slots]\ndir='~/slots'",
    )
    .unwrap();
    fs::write(home.join("slots/dead"), "invalid").unwrap();
    let out = doctor(home).output().unwrap();
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["checks"]["Heavy slots"]["ok"], false);
    let message = data["checks"]["Heavy slots"]["message"].as_str().unwrap();
    assert!(
        message.contains("slots/dead")
            && message.contains("If unused, remove the invalid slot file")
    );
}
