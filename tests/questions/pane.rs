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
