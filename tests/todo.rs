//! File contracts shared with the Python producer.
#[path = "todo/environment.rs"]
mod environment;
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

fn command(home: &Path, old: bool) -> Command {
    let mut cmd = if old {
        Command::new("python3")
    } else {
        Command::new(env!("CARGO_BIN_EXE_orch"))
    };
    cmd.arg(if old {
        "coordinator/user-todo.py"
    } else {
        "todo"
    });
    environment::isolate(&mut cmd, home);
    cmd.args(["--status-dir"])
        .arg(home.join("status"))
        .arg("--state")
        .arg(home.join("state"))
        .arg("--output")
        .arg(home.join("output"));
    cmd
}

fn run(home: &Path, old: bool) -> (String, Value) {
    let out = command(home, old).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    let state = fs::read(home.join("state")).unwrap();
    (
        fs::read_to_string(home.join("output")).unwrap(),
        serde_json::from_slice(&state).unwrap(),
    )
}

#[test]
fn same_files_as_python() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::create_dir(home.join("status")).unwrap();
    let source = home.join("status/Kit.md");
    fs::write(&source, include_str!("fixtures/todo/status.md")).unwrap();
    let (markdown, state) = run(home, true);
    assert_eq!(markdown, include_str!("fixtures/todo/output.md"));
    assert_eq!(run(home, false), (markdown, state));
    fs::write(&source, "Paused: parked workspace=Kit").unwrap();
    compare(home);
    fs::write(&source, [0xff]).unwrap();
    compare(home);
    fs::remove_file(source).unwrap();
    compare(home);
}

fn compare(home: &Path) {
    let before = fs::read(home.join("state")).unwrap();
    let expected = run(home, true);
    fs::write(home.join("state"), before).unwrap();
    assert_eq!(run(home, false), expected);
}
#[path = "todo/links.rs"]
mod links;
#[path = "todo/questions.rs"]
mod questions;
#[path = "todo/rules.rs"]
mod rules;

#[test]
fn config_respects_exported_output_and_cli_state() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let cfg = write_config(home);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    environment::isolate(&mut cmd, home);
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
fn python_reads_rust_generations_and_recovers_unreadable_sources() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::create_dir(home.join("status")).unwrap();
    let source = home.join("status/Kit.md");
    fs::write(&source, include_str!("fixtures/todo/status.md")).unwrap();
    let (markdown, state) = run(home, false);
    assert_eq!(markdown, include_str!("fixtures/todo/output.md"));
    assert_eq!(run(home, true), (markdown, state));
    fs::write(&source, [0xff]).unwrap();
    compare(home);
    fs::rename(home.join("status"), home.join("away")).unwrap();
    compare(home);
}
