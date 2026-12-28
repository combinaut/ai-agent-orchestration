use super::*;

#[test]
fn invalid_and_late_changes_preserve_prior_record() {
    let root = tempfile::tempdir().unwrap();
    let paths = [root.path().join("old"), root.path().join("new")];
    fs::write(&paths[0], "previous").unwrap();
    let record: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/record.json"
    ))
    .unwrap();
    let mut invalid = record.clone();
    invalid.as_object_mut().unwrap().remove("head");
    let (status, text) = save(&paths, &invalid, || {
        panic!("invalid record reached publication")
    })
    .unwrap_err();
    assert_eq!(status, 1);
    assert!(text.contains("fails its own check"), "{text}");
    let (status, text) = save(&paths, &record, || {
        let mut changed = record["tree"].clone();
        changed["diff"] = json!("late write");
        Ok(changed)
    })
    .unwrap_err();
    assert_eq!(status, 2, "{text}");
    assert!(text.contains("record publication") && text.contains("diff"));
    assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "previous");
    assert!(!paths[1].exists());
    assert_eq!(root.path().read_dir().unwrap().count(), 1);
}

#[test]
fn concurrent_saves() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("head.json");
    fs::write(&path, "legacy").unwrap();
    let record: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/record.json"
    ))
    .unwrap();
    let barrier = std::sync::Barrier::new(2);
    let write = |summary: &str| {
        let mut data = record.clone();
        data["items"][0]["summary"] = json!(summary);
        save(std::slice::from_ref(&path), &data, || {
            barrier.wait();
            Ok(data["tree"].clone())
        })
        .unwrap()
    };
    std::thread::scope(|scope| {
        scope.spawn(|| write("café"));
        scope.spawn(|| write("東京"));
    });
    assert_eq!(fs::read_to_string(path).unwrap(), "legacy");
    assert_eq!(root.path().read_dir().unwrap().count(), 3);
}

#[test]
fn repeated_save() {
    let root = tempfile::tempdir().unwrap();
    let paths = [root.path().join("head.json")];
    let data: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/record.json"
    ))
    .unwrap();
    let write = || save(&paths, &data, || Ok(data["tree"].clone()));
    let file = write().unwrap();
    assert_eq!(write().unwrap(), file);
    assert_eq!(root.path().read_dir().unwrap().count(), 1);
    fs::write(&file, "other").unwrap();
    assert!(write().unwrap_err().1.contains("conflicting"));
    assert_eq!(fs::read_to_string(file).unwrap(), "other");
}
