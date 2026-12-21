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
    fs::write(dir.join("a.js"), "jQuery\n").unwrap();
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
    let file = dir.join(".claude/coordinator/legacy-map.tsv");
    let result = cmd.output().unwrap();
    assert!(result.status.success(), "{result:?}");
    assert_eq!(result.stdout, b"   1 JQUERY\n   1 JSERB\n");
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
