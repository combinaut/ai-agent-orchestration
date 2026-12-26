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
