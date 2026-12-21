use super::environment::isolate;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

fn setup() -> TempDir {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let fake = home.join("fake");
    fs::write(&fake, include_str!("../fixtures/todo/herdr")).unwrap();
    fs::set_permissions(fake, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        home.join("panes"),
        r#"{"result":{"panes":[{"pane_id":"caller"},{"pane_id":"old","label":"Q: other"}]}}"#,
    )
    .unwrap();
    fs::create_dir(home.join("questions")).unwrap();
    fs::write(
        home.join("questions/go.md"),
        include_str!("../fixtures/todo/question.md"),
    )
    .unwrap();
    dir
}

fn command(home: &Path, old: bool) -> Command {
    let mut cmd = if old {
        Command::new("./ask-user-question")
    } else {
        Command::new(env!("CARGO_BIN_EXE_orch"))
    };
    if !old {
        cmd.arg("ask-user-question");
    }
    isolate(&mut cmd, home);
    cmd.env("HERDR_BIN_PATH", home.join("fake"))
        .env("HERDR_PANE_ID", "caller")
        .env("ORCH_USER_QUESTIONS_DIR", home.join("questions"));
    cmd
}

#[test]
fn same_open_and_error_contract() {
    let dir = setup();
    let home = dir.path();
    let file = home.join("questions/go.md");
    for (args, code) in [
        (vec!["go", file.to_str().unwrap()], 0),
        (vec!["close", "../bad"], 64),
        (vec!["bad", "missing"], 66),
        (vec!["other", file.to_str().unwrap()], 73),
        (vec!["hide"], 64),
    ] {
        let old = command(home, true).args(&args).output().unwrap();
        let new = command(home, false).args(args).output().unwrap();
        assert_eq!(old.status.code(), Some(code), "{old:?}");
        assert_eq!(new.status, old.status, "{new:?}");
        assert_eq!(new.stderr, old.stderr);
        assert_eq!(new.stdout, old.stdout);
    }
    let calls = fs::read_to_string(home.join("calls")).unwrap();
    assert_eq!(
        calls
            .matches("pane split caller --direction down --no-focus")
            .count(),
        2
    );
    assert_eq!(calls.matches("pane rename created Q: go").count(), 2);
    assert_eq!(
        fs::read_to_string(home.join("questions/go.asker-pane")).unwrap(),
        "caller\n"
    );
}

#[test]
fn failed_close_and_hide_keep_all_companions() {
    let dir = setup();
    let home = dir.path();
    fs::write(
        home.join("panes"),
        r#"{"result":{"panes":[{"pane_id":"created","label":"Q: go"}]}}"#,
    )
    .unwrap();
    let files = [
        "go.answer",
        "go.remind",
        "go.asker-pane",
        "go.123.answer.processing",
        "go.answer.seen",
        "go.md",
        "going.md",
    ]
    .map(|s| home.join("questions").join(s));
    for path in &files {
        fs::write(path, "test").unwrap();
    }
    let failed = command(home, false)
        .env("FAIL", "close")
        .args(["close", "go"])
        .output()
        .unwrap();
    assert_eq!(failed.status.code(), Some(1));
    assert!(files.iter().all(|p| p.exists()));
    let hide = command(home, false).args(["hide", "go"]).output().unwrap();
    assert!(hide.status.success(), "{hide:?}");
    assert!(files.iter().all(|p| p.exists()));
    let close = command(home, false).args(["close", "go"]).output().unwrap();
    assert!(close.status.success(), "{close:?}");
    assert!(files[..6].iter().all(|p| !p.exists()));
    assert!(files[6].exists());
}

#[test]
fn interrupted_open_recovers_and_failed_rename_rolls_back() {
    let dir = setup();
    let home = dir.path();
    let marker = home.join("questions/go.opening");
    fs::write(&marker, "old\n").unwrap();
    let out = command(home, false)
        .env("FAIL", "rename")
        .arg("go")
        .arg(home.join("questions/go.md"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let calls = fs::read_to_string(home.join("calls")).unwrap();
    assert!(calls.contains("pane close old"), "{out:?}");
    assert!(calls.contains("pane close created"));
    assert!(!marker.exists());
}

#[test]
fn missing_configuration_matches_shell_diagnostic() {
    let dir = setup();
    let home = dir.path();
    let run = |old| {
        command(home, old)
            .env("ORCH_CONFIG", home.join("missing"))
            .args(["close", "go"])
            .output()
            .unwrap()
    };
    let old = run(true);
    let new = run(false);
    assert_eq!(old.status.code(), Some(2));
    assert_eq!(new, old);
    assert!(!home.join("calls").exists());
}
