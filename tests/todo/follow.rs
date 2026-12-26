use super::{command, run};
use serde_json::Value;
use std::{fs, io::Write, path::Path, process::Stdio};
use tempfile::tempdir;

pub(super) fn follow(home: &Path, keys: &[u8]) -> String {
    let mut child = command(home)
        .arg("--follow")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(keys).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn workspace_labels_keep_the_answer_destination() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let home = dir.path();
    let herdr = home.join("herdr");
    fs::write(&herdr, "#!/bin/sh\nprintf '%s\\n' '{\"result\":{\"agents\":[{\"workspace_id\":\"w4\",\"name\":\"billing\",\"tokens\":{\"role\":\"architect\"}}]}}'\n").unwrap();
    fs::set_permissions(&herdr, fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir(home.join("status")).unwrap();
    fs::write(
        home.join("status/workspace-w4.md"),
        "## Waits on the user\n- Deploy?\n",
    )
    .unwrap();
    let markdown = super::run(home).0;
    assert!(markdown.contains("## billing"), "{markdown}");
    let markdown = watch_markdown(home, &herdr);
    assert!(markdown.contains("## billing"), "{markdown}");
    let screen = follow(home, b"aYes\n");
    assert!(screen.contains("billing: Deploy? = Yes"), "{screen}");
    let queue = home.join(".claude/coordinator/todo-answers");
    let record = fs::read_dir(queue).unwrap().next().unwrap().unwrap();
    let record: Value = serde_json::from_slice(&fs::read(record.path()).unwrap()).unwrap();
    assert_eq!(record["architect"], "workspace-w4");
    assert_eq!(record["heading"], "billing");
    assert_eq!(record["item_id"], "workspace-w4.md\0Deploy?");
}

fn watch_markdown(home: &Path, herdr: &Path) -> String {
    let watcher = std::process::Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("HERDR_BIN_PATH", herdr)
        .env("ORCH_USER_TODO_STATUS_DIR", home.join("status"))
        .env("ORCH_USER_TODO_STATE", home.join("state"))
        .env("ORCH_USER_TODO_OUTPUT", home.join("output"))
        .args(["watch", "todo", "--once", "--state-dir"])
        .arg(home.join("watch"))
        .output()
        .unwrap();
    assert!(watcher.status.success(), "{watcher:?}");
    fs::read_to_string(home.join("output")).unwrap()
}

#[test]
fn follow_reads_published_files_without_merging() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    assert_eq!(
        follow(home, b""),
        "\x1b[2J\x1b[HNothing waits on you.\n\nkeyboard: number then Enter to jump\n"
    );
    fs::write(
        home.join("output"),
        "## Kit.md\n- First [5m]\n- [now] Second\n- Third\n",
    )
    .unwrap();
    fs::write(home.join("state"), r#"{"dismissed":["Kit.md\u0000Third"]}"#).unwrap();
    assert_eq!(
        follow(home, b""),
        "\x1b[2J\x1b[H1. Kit.md: [5m] First\n2. Kit.md: [now] Second\n\nkeyboard: number then Enter to jump · a answer\n"
    );
    assert!(!home.join("state.lock").exists());
    assert!(follow(home, b"2\n").ends_with("agent list failed · a answer\n"));
    assert!(follow(home, b"\x1b[<0;3;2M").ends_with("agent list failed · a answer\n"));
    assert!(follow(home, b"a").ends_with("Answer: ▏ (Enter sends; Esc cancels)\n"));
}

#[test]
fn follows_pages_at_terminal_height() {
    let dir = tempdir().unwrap();
    let mut text = String::from("## A.md\n");
    text.push_str(&"- Wait\n".repeat(22));
    fs::write(dir.path().join("output"), text).unwrap();
    let output = follow(dir.path(), b"n");
    assert!(output.contains("page 1/2: n next, p prev | "));
    assert!(output.contains("\x1b[2J\x1b[H22. A.md: Wait\n\npage 2/2: "));
}

fn prepare(home: &Path) -> Value {
    fs::create_dir(home.join("status")).unwrap();
    fs::write(
        home.join("status/Kit.md"),
        include_str!("../fixtures/todo/status.md"),
    )
    .unwrap();
    run(home).1
}

#[test]
fn choices_and_free_text_dismiss_only_the_answered_generation() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let before = prepare(home);
    assert!(follow(home, b"1a").ends_with("1: Yes · 2: No · t type · Esc cancels\n"));
    let frame = follow(home, b"1a2");
    assert!(frame.contains("answer queued") && !frame.contains("(removed)"));
    let queue = home.join(".claude/coordinator/todo-answers");
    let file = fs::read_dir(&queue)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let record: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    assert_eq!(record["answer"], "No");
    assert_eq!(record["architect"], "Kit");
    let id = record["item_id"].as_str().unwrap();
    assert_eq!(record["generation"], before["first_seen"][id]);
    let output = follow(home, "aYes café\n".as_bytes());
    assert!(output.contains("Not delivered yet, queued "));
    assert!(output.contains("Nothing waits on you."));
    assert_eq!(fs::read_dir(queue).unwrap().count(), 2);
    assert_eq!(run(home).1["dismissed"].as_array().unwrap().len(), 2);
}

#[test]
fn full_queue_keeps_wait_visible() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let before = prepare(home);
    let queue = home.join(".claude/coordinator/todo-answers");
    fs::create_dir_all(&queue).unwrap();
    for i in 0..200 {
        fs::write(queue.join(format!("{i}.json")), r#"{"item_id":"other"}"#).unwrap();
    }
    assert!(follow(home, b"a1").contains("to-do answer capacity reached"));
    assert_eq!(fs::read_dir(queue).unwrap().count(), 200);
    assert_eq!(run(home).1, before);
}

#[test]
fn unreadable_status_prevents_submission() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let before = prepare(home);
    fs::remove_file(home.join("status/Kit.md")).unwrap();
    assert!(follow(home, b"a1").contains("item changed or its status file is unreadable"));
    assert!(!home.join(".claude/coordinator/todo-answers").exists());
    let after: Value = serde_json::from_slice(&fs::read(home.join("state")).unwrap()).unwrap();
    assert_eq!(after, before);
}

#[test]
fn controls_and_format_marks_stay_out_of_item_lines() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("output"),
        "## Kit.md\n- [now] a\u{200b}b\tc\x1b  d\n",
    )
    .unwrap();
    assert!(follow(dir.path(), b"").contains("1. Kit.md: [now] abc d\n"));
}
