use super::*;
use tempfile::tempdir;

#[test]
fn missing_open_work_defaults_to_no_legacy_scan() {
    let home = tempdir().unwrap();
    let layout = Layout {
        home: home.path().into(),
        orch: home.path().join(".orch"),
        ..Layout::default()
    };
    assert!(!open_work(&layout).unwrap());
}

#[test]
fn malformed_open_work_defaults_to_no_legacy_scan() {
    let home = tempdir().unwrap();
    let layout = Layout {
        home: home.path().into(),
        orch: home.path().join(".orch"),
        ..Layout::default()
    };
    let saved = layout.claude().join("coordinator/open-work.json");
    fs::create_dir_all(saved.parent().unwrap()).unwrap();
    for text in ["{", "{}", r#"{"clones":[7],"repos":[]}"#] {
        fs::write(&saved, text).unwrap();
        assert!(!open_work(&layout).unwrap());
    }
    fs::remove_file(&saved).unwrap();
    fs::create_dir(&saved).unwrap();
    assert!(!open_work(&layout).unwrap());
}

#[test]
fn valid_open_work_reads_clone_settings() {
    let home = tempdir().unwrap();
    let layout = Layout {
        home: home.path().into(),
        orch: home.path().join(".orch"),
        ..Layout::default()
    };
    let saved = layout.claude().join("coordinator/open-work.json");
    fs::create_dir_all(saved.parent().unwrap()).unwrap();
    fs::write(
        home.path().join(".orchestration.toml"),
        "[legacy]\nscan = true\n",
    )
    .unwrap();
    let mut data = serde_json::json!({"clones": [home.path()]});
    fs::write(&saved, data.to_string()).unwrap();
    assert!(!open_work(&layout).unwrap());
    data["repos"] = serde_json::json!([]);
    fs::write(saved, data.to_string()).unwrap();
    assert!(open_work(&layout).unwrap());
}
