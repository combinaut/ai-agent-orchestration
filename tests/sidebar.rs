//! Herdr plugin startup and the first published frame.
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    path::Path,
    process::Command,
    time::Duration,
};

fn exchange(listener: &UnixListener, reply: &Value) -> Value {
    let timeout = Timespec {
        tv_sec: 6,
        tv_nsec: 0,
    };
    assert_eq!(
        poll(&mut [PollFd::new(listener, PollFlags::IN)], Some(&timeout)).unwrap(),
        1
    );
    let (mut stream, _) = listener.accept().unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).unwrap();
    let request: Value = serde_json::from_str(&line).unwrap();
    writeln!(stream, "{reply}").unwrap();
    request
}
fn call(listener: &UnixListener, method: &str, result: &Value) -> Value {
    let request = exchange(listener, &json!({"result":result}));
    assert_eq!(request["method"], method);
    request["params"].clone()
}
fn launch(root: &Path, action: &str) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_orch"))
        .args(["sidebar", action])
        .env_clear()
        .env("HOME", root)
        .env("HERDR_SOCKET_PATH", root.join("sock"))
        .spawn()
        .unwrap()
}
fn setup(listener: &UnixListener, legacy: &Value, recovery: bool) {
    let data: Value = serde_json::from_str(include_str!("fixtures/sidebar.json")).unwrap();
    let snapshot = json!({"snapshot":data});
    if recovery {
        call(
            listener,
            "plugin.list",
            &json!({"plugins":[{"plugin_id":"combinaut.agents","enabled":true}]}),
        );
    }
    for i in 0..2 {
        call(listener, "session.snapshot", &snapshot);
        assert_eq!(call(listener, "agent.view.set", &json!({})), legacy["view"]);
        if i == 0 {
            call(listener, "server.reload_config", &json!({}));
        }
    }
    call(listener, "session.snapshot", &snapshot);
}
fn order(root: &Path) -> std::path::PathBuf {
    let hash = Sha256::digest(root.join("sock").as_os_str().as_encoded_bytes());
    let id = u64::from_be_bytes(hash[..8].try_into().unwrap());
    root.join(format!(".orch/state/sidebar/agent-order-{id:016x}.json"))
}
#[test]
fn recovery_publishes_legacy_layout_and_grouped_rows() {
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let root = home.path();
    let listener = UnixListener::bind(root.join("sock")).unwrap();
    let path = order(root);
    fs::create_dir_all(root.join(".orch/state/sidebar")).unwrap();
    fs::write(&path, r#"{"options":{"icons":"Font"}}"#).unwrap();
    let mut child = launch(root, "recover");
    let legacy: Value = serde_json::from_str(include_str!("fixtures/sidebar-legacy.json")).unwrap();
    setup(&listener, &legacy, true);
    for row in legacy["metadata"].as_array().unwrap() {
        let method = if row.get("pane_id").is_some() {
            "pane.report_metadata"
        } else {
            "workspace.report_metadata"
        };
        assert_eq!(call(&listener, method, &json!({})), *row);
    }
    let request = exchange(&listener, &json!({"error":"plugin_disabled"}));
    assert_eq!(request["method"], "session.snapshot");
    assert!(child.wait().unwrap().success());
    let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(saved, legacy["order"]);
    assert_eq!(
        fs::read_to_string(root.join(".orch/state/sidebar/sidebar.txt")).unwrap(),
        "shop · To-do 3\n"
    );
    assert_eq!(
        fs::read_to_string(root.join(".config/herdr/config.toml")).unwrap(),
        include_str!("fixtures/sidebar-legacy.toml")
    );
}
#[test]
fn start_acknowledges_first_frame_while_renderer_is_live() {
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let root = home.path();
    let listener = UnixListener::bind(root.join("sock")).unwrap();
    let pending = root.join(".orch/setup/journal/pending-sidebar");
    fs::create_dir_all(pending.parent().unwrap()).unwrap();
    fs::write(&pending, "").unwrap();
    let mut child = launch(root, "start");
    let legacy: Value = serde_json::from_str(include_str!("fixtures/sidebar-legacy.json")).unwrap();
    setup(&listener, &legacy, false);
    for _ in legacy["metadata"].as_array().unwrap() {
        exchange(&listener, &json!({"result":{}}));
    }
    assert!(child.wait().unwrap().success());
    exchange(&listener, &json!({"error":"plugin_disabled"}));
    assert!(!root.join(".claude").exists());
    assert!(!pending.exists());
}

#[path = "sidebar/tags.rs"]
mod tags;

#[test]
fn rejected_first_move_clears_view() {
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let root = home.path();
    let listener = UnixListener::bind(root.join("sock")).unwrap();
    let mut child = launch(root, "apply");
    let mut data: Value = serde_json::from_str(include_str!("fixtures/sidebar.json")).unwrap();
    data["workspaces"].as_array_mut().unwrap().swap(0, 1);
    call(&listener, "session.snapshot", &json!({"snapshot":data}));
    call(&listener, "agent.view.set", &json!({}));
    let request = exchange(&listener, &json!({"error":"rejected"}));
    assert_eq!(request["params"]["workspace_ids"], json!(["a", "b", "c"]));
    assert_eq!(
        call(&listener, "agent.view.clear", &json!({})),
        json!({"source":"plugin:combinaut.agents"})
    );
    assert_eq!(child.wait().unwrap().code(), Some(1));
    assert!(!order(root).exists());
}

#[path = "sidebar/settings.rs"]
mod settings;
#[path = "support/terminal.rs"]
mod terminal;

#[path = "support/setup_fixture.rs"]
mod setup_fixture;
#[path = "support/setup_sandbox.rs"]
mod setup_sandbox;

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
    assert!(
        !fs::read_to_string(config)
            .unwrap()
            .contains("combinaut.agents")
    );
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
    let data: Value = serde_json::from_str(include_str!("fixtures/sidebar.json")).unwrap();
    call(&listener, "session.snapshot", &json!({"snapshot":data}));
    call(&listener, "agent.view.set", &json!({}));
    call(&listener, "server.reload_config", &json!({}));
    assert!(child.wait().unwrap().success());
}
