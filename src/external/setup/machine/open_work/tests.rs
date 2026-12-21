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

#[test]
fn configured_session_expands_home_and_selects_live_clone() {
    use std::os::unix::fs::PermissionsExt;
    let h = tempdir().unwrap();
    let home = h.path();
    let layout = Layout {
        home: home.into(),
        orch: home.join(".orch"),
        ..Layout::default()
    };
    let clone = home.join("my clone");
    fs::create_dir(&clone).unwrap();
    fs::write(clone.join(".orchestration.local.toml"), "legacy.scan=true").unwrap();
    let bin = home.join("herdr");
    let body = serde_json::json!({"result":{"workspaces":[{"worktree":{"repo_root":clone}}]}});
    fs::write(&bin,format!("#!/bin/sh\ntest \"$*\" = 'workspace list' && test \"$HERDR_SOCKET_PATH\" = '{}/herdr.sock' && echo '{body}'\n",home.display())).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let mut settings = Settings::parse(
        "settings".into(),
        "watchers.service=true\nherdr.bin='$HOME/herdr'\nherdr.socket='${HOME}/herdr.sock'",
    )
    .unwrap();
    assert_eq!(selected_repo(&layout, &settings).unwrap(), Some(clone));
    settings.herdr = false;
    assert_eq!(selected_repo(&layout, &settings).unwrap(), None);
    settings.herdr = true;
    settings.families.legacy = true;
    assert_eq!(selected_repo(&layout, &settings).unwrap(), None);
}
