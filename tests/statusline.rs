//! Claude prompt protocol.
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
#[test]
fn prompt_and_sensors() {
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("statusline")
        .env_clear()
        .env("HOME", home.path())
        .env("HERDR_PANE_ID", "w:p")
        .env("ORCH_STATUSLINE_BLOCKS", "context,context,bad")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(br#"{"session_id":"s","model":{"id":"opus"},"context_window":{"context_window_size":200000,"remaining_percentage":81,"current_usage":{"input_tokens":120000,"cache_creation_input_tokens":30000,"cache_read_input_tokens":40500}}}"#).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        b"\x1b[0;37m81%\x1b[0m \x1b[0;37m191k\x1b[0m\n"
    );
    for (key, value) in [
        ("s", "81"),
        ("s.tokens", "190500"),
        ("s.window", "200000"),
        ("s.model", "opus"),
        ("s.usage", r#"{"model":"opus"}"#),
        ("panes/w:p", "s"),
    ] {
        assert_eq!(
            fs::read_to_string(home.path().join(".claude/context-usage").join(key)).unwrap(),
            format!("{value}\n")
        );
    }
}
