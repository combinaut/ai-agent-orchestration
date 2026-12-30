use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

fn picked() -> String {
    include_str!("../fixtures/sidebar-legacy.toml")
        .replace("auto_switch = true", "auto_switch = false")
        .replace(
            "[theme.custom.dark]",
            "name = \"nord\"\n[theme.custom.dark]",
        )
}

#[test]
fn startup_keeps_pick_in_linked_config() {
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let root = home.path();
    let listener = UnixListener::bind(root.join("sock")).unwrap();
    let config = root.join(".config/herdr/config.toml");
    let target = root.join("settings.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&target, picked()).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
    symlink(&target, &config).unwrap();
    let mut child = launch(root, "start");
    let legacy = serde_json::from_str(include_str!("../fixtures/sidebar-legacy.json")).unwrap();
    setup(&listener, &legacy, false);
    for _ in legacy["metadata"].as_array().unwrap() {
        exchange(&listener, &json!({"result":{}}));
    }
    assert!(child.wait().unwrap().success());
    exchange(&listener, &json!({"error":"plugin_disabled"}));
    let text = fs::read_to_string(&target).unwrap();
    assert!(text.contains("[theme]\nauto_switch = false\nname = \"nord\""));
    assert!(!text.contains("sidebar_bg"));
    assert!(config.is_symlink());
    assert_eq!(
        target.metadata().unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[test]
fn uninstall_keeps_pick_before_refresh() {
    let temp = setup_fixture::Home::new();
    let root = temp.path().canonicalize().unwrap();
    setup_sandbox::tools(&root);
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let orch = || setup_sandbox::isolated(&root, Path::new(env!("CARGO_BIN_EXE_orch")));
    let out = orch()
        .env("ORCH_ENV", "herdr")
        .arg("setup")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let config = home.join(".config/herdr/config.toml");
    let original = fs::read_to_string(&config).unwrap_or_default();
    fs::write(&config, format!("{original}{}", picked())).unwrap();
    let out = orch().args(["uninstall", "--yes"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        fs::read_to_string(&config).unwrap(),
        "[theme]\nauto_switch = false\nname = \"nord\"\n"
    );
}

#[test]
fn broken_markers_leave_file_untouched() {
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let root = home.path();
    let listener = UnixListener::bind(root.join("sock")).unwrap();
    let config = root.join(".config/herdr/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    let old = picked().replace("# <<< combinaut.agents palette", "");
    fs::write(&config, &old).unwrap();
    let mut child = launch(root, "configure");
    let data: Value = serde_json::from_str(include_str!("../fixtures/sidebar.json")).unwrap();
    call(&listener, "session.snapshot", &json!({"snapshot":data}));
    call(&listener, "agent.view.set", &json!({}));
    assert!(!child.wait().unwrap().success());
    assert_eq!(fs::read_to_string(config).unwrap(), old);
}
#[test]
fn uninstall_removes_late_sidebar_configuration() {
    let temp = setup_fixture::Home::new();
    let root = temp.path().canonicalize().unwrap();
    setup_sandbox::tools(&root);
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let orch = || setup_sandbox::isolated(&root, Path::new(env!("CARGO_BIN_EXE_orch")));
    let out = orch()
        .env("ORCH_ENV", "herdr")
        .arg("setup")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    configure_sidebar(orch());
    let config = home.join(".config/herdr/config.toml");
    assert!(
        fs::read_to_string(&config)
            .unwrap()
            .contains("combinaut.agents rows")
    );
    let out = orch().args(["uninstall", "--yes"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(!config.try_exists().unwrap());
}

fn configure_sidebar(mut orch: Command) {
    let socket = tempfile::tempdir_in("/tmp").unwrap();
    let path = socket.path().join("sock");
    let listener = UnixListener::bind(&path).unwrap();
    let mut child = orch
        .env("HERDR_SOCKET_PATH", path)
        .args(["sidebar", "configure"])
        .spawn()
        .unwrap();
    let data: Value = serde_json::from_str(include_str!("../fixtures/sidebar.json")).unwrap();
    call(&listener, "session.snapshot", &json!({"snapshot":data}));
    call(&listener, "agent.view.set", &json!({}));
    call(&listener, "server.reload_config", &json!({}));
    assert!(child.wait().unwrap().success());
}
