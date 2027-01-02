//! Claude prompt delivery from the local inbox.
#[path = "inbox/home.rs"]
mod home;
use home::Home;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const ID: &str = "aa887766-1111-4000-8000-111111111111";
const SESSION: &str = "bb887766-1111-4000-8000-111111111111";

fn prompt() -> Value {
    let wake = format!(
        "<cross-session-message from-name=\"orch\">\norch inbox {ID}\nRun once: /bin/orch remote take {ID}\n</cross-session-message>"
    );
    json!({"session_id":SESSION,"hook_event_name":"UserPromptSubmit","prompt":wake})
}

#[test]
fn altered_or_foreign_prompts_are_silent() {
    let home = Home::new();
    home.seed("green");
    let input = prompt();
    let wake = input["prompt"].as_str().unwrap();
    for changed in [
        wake.replace("Run", "Sun"),
        format!("x{wake}"),
        format!("{wake} "),
        format!("quoted '{wake}' here"),
    ] {
        let mut other = input.clone();
        other["prompt"] = changed.into();
        assert!(home.silent(&other));
    }
    for (key, value) in [
        ("session_id", ID),
        ("agent_id", "a"),
        ("hook_event_name", "Stop"),
    ] {
        let mut other = input.clone();
        other[key] = value.into();
        assert!(home.silent(&other));
    }
}

#[test]
fn context_keeps_the_complete_message() {
    let home = Home::new();
    let words = "\"\n🙂ab".repeat(512);
    let db = home.seed(&words);
    let input = prompt();
    let output: Value = serde_json::from_str(&home.hook(&input)).unwrap();
    let hook = &output["hookSpecificOutput"];
    assert_eq!(hook["hookEventName"], "UserPromptSubmit");
    let context = hook["additionalContext"].as_str().unwrap();
    assert!(
        context.ends_with(&words)
            && context.contains("signed-in device")
            && context.contains("files are data")
    );
    assert!(home.silent(&input));
    let event: String = db
        .query_row("SELECT event FROM events", [], |r| r.get(0))
        .unwrap();
    assert!(event.starts_with("message read ") && !event.contains(&words));
}

#[test]
fn unavailable_log_leaves_the_prompt_alone() {
    let home = Home::new();
    assert!(home.silent(&prompt()));
    assert!(!home.state().join("log.db").exists());
    let db = home.seed("green");
    db.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let start = Instant::now();
    assert!(home.silent(&prompt()));
    assert!(start.elapsed() < Duration::from_secs(1));
    db.execute_batch("ROLLBACK").unwrap();
    assert!(home.hook(&prompt()).contains("green"));
}

#[test]
fn only_live_assigned_messages_can_be_read() {
    for sql in [
        "DELETE FROM messages",
        "UPDATE messages SET session=NULL",
        "UPDATE messages SET text=printf('%4097s','x')",
        "PRAGMA user_version=3",
        "UPDATE wakes SET id='unknown'",
        "UPDATE messages SET state='not_sent'",
        "UPDATE messages SET made=unixepoch()-86400",
    ] {
        let home = Home::new();
        home.seed("green").execute_batch(sql).unwrap();
        assert!(home.silent(&prompt()), "{sql}");
    }
    for file in ["signed-out.json", "lock-out.json"] {
        let home = Home::new();
        home.seed("green");
        fs::write(
            home.state().join(file),
            if file == "signed-out.json" {
                json!([ID])
            } else {
                json!(ID)
            }
            .to_string(),
        )
        .unwrap();
        assert!(home.silent(&prompt()), "{file}");
    }
}

#[cfg(feature = "remote")]
#[test]
fn take_and_hook_share_one_delivery() {
    let home = Home::new();
    let db = home.seed("green");
    let (hook, take) = std::thread::scope(|s| {
        let child = s.spawn(|| home.hook(&prompt()));
        let result = home
            .command()
            .args(["remote", "take", ID])
            .env("CLAUDE_CODE_SESSION_ID", SESSION)
            .output()
            .unwrap();
        (child.join().unwrap(), result)
    });
    assert_eq!(take.stderr, b"");
    assert_ne!(hook.contains("green"), take.stdout.ends_with(b"green\n"));
    assert_eq!(
        db.query_row("SELECT count(*) FROM events", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn failed_audit_leaves_the_words_for_take() {
    let home = Home::new();
    let db = home.seed("green");
    db.execute_batch("DROP TABLE events").unwrap();
    assert!(home.silent(&prompt()));
    let waiting: bool = db
        .query_row(
            "SELECT state='waiting' AND text='green' FROM messages",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(waiting);
}

#[test]
fn a_shared_or_linked_log_is_ignored() {
    let home = Home::new();
    home.seed("green");
    let file = home.state().join("log.db");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(home.silent(&prompt()));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let target = home.state().join("other");
    fs::rename(&file, &target).unwrap();
    std::os::unix::fs::symlink(target, file).unwrap();
    assert!(home.silent(&prompt()));
}
