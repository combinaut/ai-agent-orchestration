//! Interactive terminal contracts for the Herdr panels.
#[path = "support/terminal.rs"]
mod terminal;
use rustix::termios::tcgetattr;
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path, process::Command, time::Duration};
use subprocess::Exec;
use terminal::{Popup, picture, restored, terminal};

fn run(home: &Path, name: &str, before: &[u8], keys: &[u8]) -> (String, String) {
    let (mut master, slave) = terminal();
    let attributes = tcgetattr(&slave).unwrap();
    master.write_all(before).unwrap();
    let child = Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args([name, "--popup"])
            .env_clear()
            .env("HOME", home)
            .env("PATH", home)
            .env("HERDR_SOCKET_PATH", "test")
            .env("TERM", "xterm-256color")
            .env("NO_COLOR", "1")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    );
    let first = picture(&mut master, b"\x1b[?2026l");
    master.write_all(keys).unwrap();
    let rest = picture(&mut master, b"\x1b[?1049l");
    let status = child
        .0
        .wait_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert!(status.success(), "{first}{rest}");
    restored(&slave, &attributes);
    (first, rest)
}
fn data(home: &Path) -> std::path::PathBuf {
    let dir = home.join(".claude/coordinator");
    fs::create_dir_all(&dir).unwrap();
    dir
}
fn todo(home: &Path) -> std::path::PathBuf {
    let root = data(home);
    fs::create_dir(root.join("status")).unwrap();
    fs::write(
        root.join("status/Kit.md"),
        include_str!("fixtures/todo/status.md"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home)
        .arg("todo")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    root
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn answer_preserves_order_and_owner_through_click_and_interrupt() {
    let home = tempfile::tempdir().unwrap();
    let root = todo(home.path());
    let (first, _) = run(
        home.path(),
        "todo",
        b"d",
        b"2ahelx\x7flo\x1b[<0;4;3M!\r\x03",
    );
    assert!(first.contains("Ship now?"), "{first}");
    let answer = fs::read_dir(root.join("todo-answers"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let record = read(&answer.path());
    assert_eq!(record["answer"], "hello!");
    assert!(record["text"].as_str().unwrap().starts_with("Read"));
    run(home.path(), "todo", b"", b"2c\x1b");
    assert!(!answer.path().exists());
    assert_eq!(
        read(&root.join("user-todo.state.json"))["dismissed"],
        json!([])
    );
}

#[test]
fn todo_q_keeps_it_open_and_escape_ignores_later_keys() {
    let home = tempfile::tempdir().unwrap();
    let root = todo(home.path());
    run(home.path(), "todo", b"", b"\x1b[<2;4;5M\x03d");
    assert!(!root.join("user-todo-state.json").exists());
    run(home.path(), "todo", b"", b"qQrt30m\r\x1b");
    let state = read(&root.join("user-todo-state.json"));
    assert_eq!(state["later"].as_object().unwrap().len(), 1);
}

fn quota(home: &Path) -> std::path::PathBuf {
    let path = data(home).join("quota-popup.json");
    let now = jiff::Timestamp::now().as_duration().as_secs_f64();
    let alert = json!({"key":"window","provider":"claude","suggestion":"codex","label":"Weekly","reset":now+7200.,"at":now,"left":12.,"remaining":600.});
    fs::write(
        &path,
        json!({"active":{"test":alert},"windows":{}}).to_string(),
    )
    .unwrap();
    path
}

#[test]
fn quota_ignores_early_apply_and_takes_only_first_choice() {
    let home = tempfile::tempdir().unwrap();
    let path = quota(home.path());
    let (first, _) = run(home.path(), "quota", b"a", b"ra");
    assert!(first.contains("Apply until reset"), "{first}");
    let state = read(&path);
    assert!(state["worker_avoidances"].is_null());
    assert!(state["windows"]["window"]["remind_at"].is_number());
    assert_eq!(state["active"], json!({}));
}

#[test]
fn quota_requires_a_picture_to_claim() {
    let home = tempfile::tempdir().unwrap();
    let path = quota(home.path());
    let output = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home.path())
        .env("HERDR_SOCKET_PATH", "test")
        .arg("quota")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(read(&path)["windows"], json!({}));
    run(home.path(), "quota", b"", b"ai");
    assert!(read(&path)["worker_avoidances"]["claude"].is_number());
}

#[test]
fn quota_q_keeps_it_open_and_escape_dismisses_the_alert() {
    let home = tempfile::tempdir().unwrap();
    let path = quota(home.path());
    run(home.path(), "quota", b"", b"qQ\x1b");
    let state = read(&path);
    assert_eq!(state["active"], json!({}));
    assert!(state["windows"]["window"]["remind_at"].is_null());
}

#[test]
fn usage_q_keeps_it_open_and_escape_closes_after_switching_tabs() {
    let home = tempfile::tempdir().unwrap();
    let root = data(home.path());
    saved(home.path(), &root);
    let (first, next) = run(home.path(), "usage", b"q", b"qQ2\x1b");
    let cursor = regex::Regex::new(r"\x1b\[[0-9]+;[0-9]+H").unwrap();
    let first = cursor.replace_all(&first, " ");
    for expected in [
        "Overview",
        "Claude",
        "Codex",
        "Pro",
        "75.0% left",
        "25% in reserve",
        "🬋",
        "updated just now",
    ] {
        assert!(first.contains(expected), "{expected}: {first}");
    }
    assert!(!first.contains("Gemini"));
    assert!(!first.contains("mail@example.org"));
    assert!(next.contains("mail@example.org"), "{next}");
}

fn saved(home: &Path, root: &Path) {
    let now = jiff::Timestamp::now().as_duration().as_secs_f64();
    let weekly = json!({"label":"Weekly","duration":604_800.,"used":25.,"reset":now+302_400.,"observed":now});
    fs::write(
        root.join("usage-cache.json"),
        json!({"limits":{"claude":[weekly]}}).to_string(),
    )
    .unwrap();
    fs::write(
        home.join(".claude.json"),
        r#"{"oauthAccount":{"organizationType":"claude_pro","emailAddress":"mail@example.org"}}"#,
    )
    .unwrap();
}
