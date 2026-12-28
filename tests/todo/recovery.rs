use super::*;

#[test]
fn corrupt_state_is_rebuilt_from_current_waits() {
    check_recovery(&["todo"]);
    check_recovery(&["watch", "todo", "--once"]);
}

fn check_recovery(args: &[&str]) {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let coord = root.join(".claude/coordinator");
    fs::create_dir_all(coord.join("status")).unwrap();
    fs::write(
        coord.join("status/Kit.md"),
        "## Waits on the user\n- Deploy?",
    )
    .unwrap();
    let state = coord.join("user-todo.state.json");
    for bad in CORRUPT {
        fs::write(&state, bad).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_orch"))
            .env_clear()
            .env("HOME", root)
            .env("PATH", root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("warning: invalid to-do state"));
        let saved: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        assert!(saved["first_seen"]["Kit.md\0Deploy?"].is_number());
        assert!(
            fs::read_to_string(coord.join("user-todo.md"))
                .unwrap()
                .contains("Deploy?")
        );
    }
}

const CORRUPT: &[&[u8]] = &[
    br#"{"dismissed":["x"],"first_seen":{"x":"old"}}"#,
    br#"{"items":{"x":{"id":"x","text":"a"}}}"#,
    b"{",
    b"[]",
    b"\xff",
];

#[test]
fn malformed_timestamps_keep_dismissed_waits() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::create_dir(home.join("status")).unwrap();
    fs::write(
        home.join("status/Kit.md"),
        "## Waits on the user\n- Deploy?",
    )
    .unwrap();
    let id = "Kit.md\0Deploy?";
    let state = serde_json::json!({"dismissed":[id], "first_seen":"bad"});
    fs::write(home.join("state"), state.to_string()).unwrap();
    let out = command(home).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("warning: invalid to-do state"));
    let saved: Value = serde_json::from_slice(&fs::read(home.join("state")).unwrap()).unwrap();
    assert_eq!(saved["dismissed"], state["dismissed"]);
    assert!(saved["first_seen"][id].is_number());
    assert_eq!(
        fs::read_to_string(home.join("output")).unwrap(),
        "Nothing waits on you.\n"
    );
}
