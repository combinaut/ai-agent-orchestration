//! Isolated paging through the shared GitHub client.
use std::{fs, os::unix::fs::PermissionsExt, process::Command};
#[test]
fn partial_page_retries_same_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fake(root);
    let result = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .args([
            "watch",
            "prs",
            "--scope",
            "repo:test/example",
            "--once",
            "--state-dir",
        ])
        .arg(root)
        .status()
        .unwrap();
    assert!(result.success());
    let requests = fs::read_to_string(root.join("requests")).unwrap();
    let pages = requests.lines().collect::<Vec<_>>();
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0], pages[1]);
    assert_ne!(pages[1], pages[2]);
}
fn fake(root: &std::path::Path) {
    let gh = root.join("gh");
    fs::write(
        &gh,
        r#"#!/bin/sh
/bin/cat >> "$HOME/requests"
echo >> "$HOME/requests"
if [ ! -e "$HOME/once" ]; then
  echo retry > "$HOME/once"
  echo '{"data":{"search":null},"errors":[{"message":"partial"}]}'
  exit 1
fi
echo '{"data":{"viewer":{"login":"me"},"search":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}'
"#,
    )
    .unwrap();
    fs::set_permissions(gh, fs::Permissions::from_mode(0o700)).unwrap();
}
