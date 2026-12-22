use super::{Command, Stdio, fs};
use std::{
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Output,
};

#[test]
fn failed_publications_leave_no_temporary_files() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".claude/context-usage");
    let panes = dir.join("panes");
    let record = panes.join("w:p");
    fs::create_dir_all(&panes).unwrap();
    fs::write(&record, "previous-session\n").unwrap();
    fs::set_permissions(&panes, fs::Permissions::from_mode(0o500)).unwrap();
    fs::create_dir(dir.join("abc.usage")).unwrap();
    let result = attempt_publication(home.path());
    fs::set_permissions(&panes, fs::Permissions::from_mode(0o700)).unwrap();
    let result = result.unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, b"\n");
    let messages = String::from_utf8(result.stderr).unwrap();
    for key in ["abc.usage", "panes/w:p"] {
        assert!(messages.contains(&format!(
            "statusline: cannot write {}",
            dir.join(key).display()
        )));
    }
    assert_eq!(fs::read_to_string(record).unwrap(), "previous-session\n");
    assert_eq!(fs::read_dir(panes).unwrap().count(), 1);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
}

fn attempt_publication(home: &Path) -> io::Result<Output> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("statusline")
        .env_clear()
        .env("HOME", home)
        .env("HERDR_PANE_ID", "w:p")
        .env("ORCH_STATUSLINE_BLOCKS", "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"session_id":"abc","cost":{"total_cost_usd":1}}"#)?;
    child.wait_with_output()
}
