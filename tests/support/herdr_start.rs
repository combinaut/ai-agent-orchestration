use super::{Server, Value, command, fs, prepare, run, setup_fixture};
use std::os::unix::fs::PermissionsExt;

#[test]
#[ignore = "requires the checksum-verified Herdr release"]
fn start_coordinator() {
    let home = setup_fixture::Home::new();
    let root = home.path();
    prepare(root);
    stub_claude(root);
    let _server = Server::start(root);
    for _ in 0..2 {
        let out = command(root, "orch")
            .env("HERDR_ENV", "1")
            .arg("start")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    let agents: Value = serde_json::from_str(&run(root, "herdr", &["agent", "list"])).unwrap();
    let rows = agents["result"]["agents"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["agent"], "claude");
    assert_eq!(rows[0]["focused"], true);
    let id = rows[0]["workspace_id"].as_str().unwrap();
    let space: Value =
        serde_json::from_str(&run(root, "herdr", &["workspace", "get", id])).unwrap();
    assert_eq!(space["result"]["workspace"]["label"], "Coordinator");
    let prompts = fs::read_to_string(root.join("prompts")).unwrap();
    assert_eq!(prompts.lines().count(), 1);
    assert!(prompts.ends_with(" /coordinate\n"));
}

fn stub_claude(root: &std::path::Path) {
    let stub = root.join("bin/claude");
    fs::write(
        &stub,
        r#"#!/bin/sh
if [ "$*" = 'auth status' ]; then exit 0; fi
echo "$@" >> "$HOME/prompts"
printf 'Claude Code\n❯ \n? for shortcuts\n'
read -r line
"#,
    )
    .unwrap();
    fs::set_permissions(stub, fs::Permissions::from_mode(0o700)).unwrap();
}
