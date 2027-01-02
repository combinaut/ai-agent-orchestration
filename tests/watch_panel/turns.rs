use super::*;
use std::{io::Write, process::Stdio};

const SID: &str = "00000000-1111-2222-3333-444444444444";

fn hook(root: &Path, prompt: &str) {
    event(root, "UserPromptSubmit", prompt);
}

fn event(root: &Path, name: &str, prompt: &str) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .env("HERDR_PANE_ID", "p")
        .arg("claude-event")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let event = json!({"session_id":SID,"prompt_id":"question","transcript_path":root.join(format!(".claude/projects/test/{SID}.jsonl")),"hook_event_name":name,"prompt":prompt});
    writeln!(child.stdin.take().unwrap(), "{event}").unwrap();
    assert!(child.wait().unwrap().success());
}

#[test]
fn claude_only_records_owner_prompts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let markers = root.join(".claude/coordinator/watchers/todo-turns");
    for prompt in [
        "<agent-message from=\"worker\">tests are green</agent-message>",
        "orch inbox abc",
        "/loop check",
        "",
    ] {
        hook(root, prompt);
        assert!(!markers.exists());
    }
}

#[test]
fn only_owner_sources_hold_after_the_transcript_arrives() {
    for source in ["system", "", "typed", "queued", "suggestion_accepted"] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        chat(root);
        hook(root, "Hourly look, say ok.");
        run(root, "todo");
        assert!(review::read(root)["review"]["holds"].is_null());
        let other = json!({"type":"user","promptId":"other","timestamp":"2027-01-01T00:00:02Z"});
        let row = json!({"type":"user","promptId":"question","promptSource":source,"timestamp":"2027-01-01T00:00:01Z"});
        fs::write(
            root.join(format!(".claude/projects/test/{SID}.jsonl")),
            format!("{row}\n{other}\n"),
        )
        .unwrap();
        run(root, "todo");
        assert_eq!(
            review::read(root)["review"]["holds"].is_object(),
            matches!(source, "typed" | "queued" | "suggestion_accepted"),
            "{source}"
        );
    }
}

#[cfg(feature = "remote")]
#[test]
fn only_taken_messages_for_the_bound_session_hold_questions() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    review::due(root);
    let dir = root.join(".orch/state/remote");
    fs::create_dir_all(&dir).unwrap();
    let db = rusqlite::Connection::open(dir.join("log.db")).unwrap();
    db.execute_batch("CREATE TABLE messages(session TEXT,state TEXT,changed INTEGER);
        INSERT INTO messages VALUES ('other','read',25),('00000000-1111-2222-3333-444444444444','waiting',20);").unwrap();
    run(root, "todo");
    assert!(review::read(root)["review"]["holds"].is_null());
    db.execute_batch("UPDATE messages SET state='read'")
        .unwrap();
    run(root, "todo");
    assert_eq!(
        review::read(root)["review"]["holds"]["workspace-w1.md\0Deploy?"],
        20,
        "{}",
        review::read(root)
    );
}

#[test]
fn delivery_releases_the_answer_lock_for_each_peer_call() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup(root, "Kit");
    for name in ["herdr", "codex"] {
        let file = root.join(name);
        let script = fs::read_to_string(&file).unwrap();
        let probe = r#"/usr/bin/perl -e 'open my $f, ">>", "$ENV{HOME}/.claude/coordinator/questions/.answers.lock" or die; flock($f,6) or die' || echo "$0" >> "$HOME/locked""#;
        fs::write(file, format!("#!/bin/sh\n{probe}\n{script}")).unwrap();
    }
    run(root, "inbox");
    assert!(root.join("messages").exists());
    assert!(!root.join("locked").exists());
}

#[test]
fn delivery_does_not_restore_a_replaced_record() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = setup(root, "Kit");
    fs::write(
        root.join("codex"),
        r#"#!/bin/sh
echo '{"replacement":true}' > "$HOME/.claude/coordinator/todo-answers/key.json"
"#,
    )
    .unwrap();
    run(root, "inbox");
    assert_eq!(
        fs::read_to_string(path).unwrap().trim(),
        r#"{"replacement":true}"#
    );
}

#[test]
fn inbox_skips_an_answer_reserved_after_the_alert() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = setup(root, "Kit");
    let mut row: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    row["sending"] = 1.into();
    fs::write(&path, row.to_string()).unwrap();
    run(root, "inbox");
    assert!(!root.join("messages").exists());
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap(),
        row
    );
}

fn chat(root: &Path) -> std::path::PathBuf {
    review::due(root);
    let coord = root.join(".claude/coordinator");
    fs::write(
        coord.join("watchers/bindings/architect-w1.json"),
        json!({"runtime":"claude","session_id":SID}).to_string(),
    )
    .unwrap();
    fs::create_dir_all(root.join(".claude/projects/test")).unwrap();

    root.join(format!(".claude/projects/test/{SID}.jsonl"))
}

#[path = "claude.rs"]
mod claude;
