use super::*;
use tempfile::tempdir;

#[test]
fn missing_open_work_defaults_to_no_legacy_scan() {
    let home = tempdir().unwrap();
    let layout = Layout {
        home: home.path().into(),
        ..Layout::default()
    };
    assert!(!open_work(&layout).unwrap());
}

#[test]
fn malformed_open_work_reports_the_saved_path() {
    let home = tempdir().unwrap();
    let layout = Layout {
        home: home.path().into(),
        ..Layout::default()
    };
    let saved = layout.claude().join("coordinator/open-work.json");
    fs::create_dir_all(saved.parent().unwrap()).unwrap();
    for text in ["{", "{}", r#"{"clones":[7]}"#] {
        fs::write(&saved, text).unwrap();
        let error = open_work(&layout).unwrap_err();
        assert!(matches!(error, Error::Read(path, source)
            if path == saved && source.kind() == io::ErrorKind::InvalidData));
    }
}

#[test]
fn valid_open_work_reads_clone_settings() {
    let home = tempdir().unwrap();
    let layout = Layout {
        home: home.path().into(),
        ..Layout::default()
    };
    let saved = layout.claude().join("coordinator/open-work.json");
    fs::create_dir_all(saved.parent().unwrap()).unwrap();
    let data = serde_json::json!({"clones": [home.path()]});
    fs::write(saved, data.to_string()).unwrap();
    fs::write(
        home.path().join(".orchestration.toml"),
        "[legacy]\nscan = true\n",
    )
    .unwrap();
    assert!(open_work(&layout).unwrap());
}
