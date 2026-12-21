//! Legacy CLI contracts.
use std::{fs, path::Path, process::Command};
fn git(dir: &Path, args: &[&str]) {
    assert!(
        Command::new("git")
            .current_dir(dir)
            .env_clear()
            .env("HOME", dir)
            .env("PATH", "/usr/bin:/bin")
            .args(args)
            .status()
            .unwrap()
            .success()
    );
}
fn seed(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    fs::write(
        dir.join(".orchestration.toml"),
        include_str!("../coordinator/watchers/fixtures/legacy-rules.toml"),
    )
    .unwrap();
    fs::write(
        dir.join("a.js"),
        format!("{}\njQuery\n", "x".repeat(17 * 1024 * 1024)),
    )
    .unwrap();
    fs::write(dir.join("empty.js.erb"), "").unwrap();
    fs::write(dir.join("binary.js"), "jQuery\0").unwrap();
    git(dir, &["add", "."]);
    git(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "seed",
        ],
    );
    git(dir, &["clone", "-q", ".", "clone"]);
}
#[test]
fn map_matches_committed_examples() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    seed(dir);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.current_dir(dir)
        .env_clear()
        .env("HOME", dir)
        .env("PATH", "/usr/bin:/bin")
        .args(["legacy", "map", "clone"]);
    let file = dir.join(".orch/state/legacy/legacy-map.tsv");
    let result = cmd.output().unwrap();
    assert!(result.status.success(), "{result:?}");
    let width = if cfg!(target_os = "linux") { 7 } else { 4 };
    assert_eq!(
        result.stdout,
        format!("{:width$} JQUERY\n{:width$} JSERB\n", 1, 1).as_bytes()
    );
    let expected = "JQUERY\ta.js\nJSERB\tempty.js.erb\n";
    assert_eq!(fs::read_to_string(&file).unwrap(), expected);
    let local = dir.join("clone/.orchestration.local.toml");
    fs::write(&local, "[legacy]\nrules=[]\n").unwrap();
    let skipped = cmd.output().unwrap();
    assert!(skipped.status.success());
    assert_eq!(
        skipped.stderr,
        b"legacy-map.sh: clone has no [[legacy.rules]] in its repo settings; nothing to map\n"
    );
    fs::write(local, "[legacy]\nextra_pattern='x'").unwrap();
    assert_eq!(cmd.output().unwrap().status.code(), Some(1));
    assert_eq!(fs::read_to_string(file).unwrap(), expected);
}
const GH: &str = r#"#!/bin/sh
case "$*" in
 "pr view "*) echo '{"baseRefName":"a/b","headRefOid":"123"}';;
 *".orchestration.toml?ref=a%2Fb") printf '[[legacy.rules]]\nkind="OLD"\npaths=["**"]\n';;
 "pr diff "*) if [ -n "$LARGE" ];then echo too_large >&2;exit 1;fi
 printf 'diff --git a/a b/a\n+++ b/a\n@@ -1 +1 @@\n+hi\n';;
 "api --paginate "*) echo '[{"filename":"a","status":"added","additions":1}]';;
 "api repos/o/r/contents/a?ref=123") printf "%s\n" '{"encoding":"base64","size":3,"content":"aG\nkK"}';;
 *) exit 2;;
esac
"#;

#[test]
fn scan_normal_and_patchless() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    let gh = dir.join("gh");
    fs::write(&gh, GH).unwrap();
    fs::set_permissions(gh, fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .env("HOME", dir)
        .env("PATH", dir)
        .args(["legacy", "scan", "1", "o/r"]);
    for large in ["", "yes"] {
        let result = cmd.env("LARGE", large).output().unwrap();
        assert!(result.status.success(), "{result:?}");
        assert_eq!(result.stdout, b"OLD    a: hi\n");
    }
}

#[test]
fn fetch_error_keeps_git_status_and_output() {
    let home = tempfile::tempdir().unwrap();
    git(home.path(), &["init", "-q"]);
    let out = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home.path())
        .env("PATH", "/usr/bin:/bin")
        .args(["legacy", "map"])
        .arg(home.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(128));
    assert_eq!(out.stdout, b"");
    assert!(!home.path().join(".claude").exists());
}

#[path = "legacy/history.rs"]
mod history;
