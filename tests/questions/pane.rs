use super::*;

#[test]
fn question_subcommand_opens_pane() {
    let root = fixture();
    let dir = root.path();
    let result = command(dir, false)
        .args(["ask-user-question", "why", "why.md"])
        .output()
        .unwrap();
    assert!(result.status.success());
    assert_eq!(read(dir, "why.asker-pane"), "caller\n");
    assert!(read(dir, "calls").contains("pane run q exec "));
}

#[test]
fn restored_shell_retries_a_due_reminder_until_split_succeeds() {
    let root = fixture();
    let d = root.path();
    fs::write(d.join("why.remind"), "1").unwrap();
    let rows = r#"[{"pane_id":"todo","label":"To-do"},{"pane_id":"q","label":"Q: why"}]"#;
    for fail in ["split", ""] {
        assert!(
            command(d, false)
                .args(["watch", "answers", "--once", "--state-dir", "state"])
                .env("ROWS", rows)
                .env("FAIL", fail)
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(d.join("why.remind").exists(), fail == "split");
    }
    assert!(read(d, "calls").contains("pane close q"));
    assert!(read(d, "calls").contains("pane split todo"));
}

#[test]
fn watcher_restores_only_an_unanswered_shell_with_a_free_lease() {
    let root = fixture();
    let d = root.path();
    let live = fs::File::create(d.join("why.live")).unwrap();
    let scan = |rows: &str| {
        let result = command(d, false)
            .args(["watch", "answers", "--once", "--state-dir", "state"])
            .env("ROWS", rows)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    };
    let rows = r#"[{"pane_id":"todo","label":"To-do"},{"pane_id":"q","label":"Q: why"}]"#;
    scan(ROWS);
    live.lock().unwrap();
    scan(rows);
    live.unlock().unwrap();
    scan(rows);
    live.lock().unwrap();
    scan(rows);
    live.unlock().unwrap();
    fs::write(d.join("why.answer"), "yes").unwrap();
    scan(rows);
    scan(rows);
    let calls = read(d, "calls");
    assert_eq!(calls.matches("pane close q").count(), 1);
    assert_eq!(calls.matches("pane run q exec ").count(), 1);
}

#[test]
fn watcher_restores_a_new_question_under_an_answered_name() {
    let root = fixture();
    let d = root.path();
    fs::write(d.join("why.12.answer.seen"), "yes").unwrap();
    fs::write(d.join("why.md"), "Another question?").unwrap();
    fs::write(d.join("why.live"), "").unwrap();
    assert!(
        command(d, false)
            .args(["ask", "why", "why.md"])
            .status()
            .unwrap()
            .success()
    );
    let rows = r#"[{"pane_id":"todo","label":"To-do"},{"pane_id":"q","label":"Q: why"}]"#;
    assert!(
        command(d, false)
            .args(["watch", "answers", "--once", "--state-dir", "state"])
            .env("ROWS", rows)
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(read(d, "calls").matches("pane run q exec ").count(), 2);
}
