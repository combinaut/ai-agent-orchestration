//! To-do file contracts.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

fn command(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear().env("HOME", home).arg("todo");
    if home.join("herdr").is_file() {
        cmd.env("HERDR_BIN_PATH", home.join("herdr"));
    }
    cmd.args(["--status-dir"])
        .arg(home.join("status"))
        .arg("--state")
        .arg(home.join("state"))
        .arg("--output")
        .arg(home.join("output"));
    cmd
}

fn run(home: &Path) -> (String, Value) {
    let out = command(home).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    let state = fs::read(home.join("state")).unwrap();
    (
        fs::read_to_string(home.join("output")).unwrap(),
        serde_json::from_slice(&state).unwrap(),
    )
}

#[path = "todo/links.rs"]
mod links;

#[path = "todo/rules.rs"]
mod rules;

#[test]
fn broken_settings_name_the_file_and_line() {
    let root = tempdir().unwrap();
    let config = root.path().join("settings.toml");
    fs::write(&config, "[heavy_slots]\nmax = \n").unwrap();
    let out = command(root.path())
        .env("ORCH_CONFIG", &config)
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && error.contains("settings.toml") && error.contains("line 2"),
        "{error}"
    );
}

#[test]
fn config_respects_exported_output_and_cli_state() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let cfg = write_config(home);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear().env("HOME", home);
    let output = home.join("override");
    let state = home.join("state");
    let out = cmd
        .env("ORCH_CONFIG", cfg)
        .env("ORCH_USER_TODO_OUTPUT", &output)
        .env("ORCH_USER_TODO_STATE", home.join("unused"))
        .current_dir(home)
        .args(["todo", "--state"])
        .arg(&state)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(state.exists() && !home.join("unused").exists());
    assert_eq!(
        fs::read_to_string(output).unwrap(),
        include_str!("fixtures/todo/output.md")
    );
}

fn write_config(home: &Path) -> std::path::PathBuf {
    let cfg = home.join("settings.toml");
    let status = home.join("from config");
    fs::create_dir(&status).unwrap();
    fs::write(
        status.join("Kit.md"),
        include_str!("fixtures/todo/status.md"),
    )
    .unwrap();
    fs::write(
        &cfg,
        format!(
            "[user_todo]\nstatus_dir = '{}'\noutput = 'unused'\n",
            status.display()
        ),
    )
    .unwrap();
    cfg
}

#[test]
fn generations_survive_unreadable_sources() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::create_dir(home.join("status")).unwrap();
    let source = home.join("status/Kit.md");
    fs::write(&source, include_str!("fixtures/todo/status.md")).unwrap();
    let (markdown, state) = run(home);
    assert_eq!(markdown, include_str!("fixtures/todo/output.md"));
    assert_eq!(run(home), (markdown.clone(), state.clone()));
    fs::write(&source, [0xff]).unwrap();
    assert_eq!(run(home).1, state);
    fs::rename(home.join("status"), home.join("away")).unwrap();
    assert_eq!(run(home).1, state);
}

#[test]
fn unreadable_state_preserves_output() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::create_dir(home.join("state")).unwrap();
    fs::write(home.join("output"), "saved").unwrap();
    assert!(!command(home).output().unwrap().status.success());
    assert!(home.join("state").is_dir());
    assert_eq!(fs::read_to_string(home.join("output")).unwrap(), "saved");
}

#[path = "todo/follow.rs"]
mod follow;
#[path = "todo/jump.rs"]
mod jump;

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
