use super::*;

#[test]
fn move_preserves_occupied_slot_destination() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    seed(&layout.claude().join("orchestration.toml"));
    fs::create_dir(layout.claude().join("heavy-slots")).unwrap();
    seed(&layout.orch.join("state/slots/worker"));
    assert!(inspect(&layout).is_err());
}

#[test]
fn move_requires_recorded_target_until_complete() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = fixture(tmp.path());
    let old = layout.claude().join("orchestration.toml");
    seed(&old);
    resume(&layout);
    fs::remove_file(layout.orch.join("settings.toml")).unwrap();
    assert!(inspect(&layout).is_err());
    fs::remove_file(old).unwrap();
    assert!(inspect(&layout).is_err());
}
