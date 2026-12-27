//! Checks executable discovery through the setup command.

use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};

use tempfile::tempdir;

fn probe_file(path: &Path, mode: u32) {
    fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

fn plan(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_orch"));
    command
        .args(["setup", "plan", "--source"])
        .arg(home)
        .current_dir(home)
        .env_clear()
        .env("HOME", home);
    command
}

fn assert_error(output: Output, error: &str) {
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(error), "{stderr}");
}

#[test]
fn native_setup_needs_no_interpreter() {
    let home = tempdir().unwrap();
    probe_file(&home.path().join("jq"), 0o700);
    let output = plan(home.path()).env("PATH", home.path()).output().unwrap();
    assert_error(output, "install-paths");
}

#[test]
fn non_executable_jq_does_not_satisfy_preflight() {
    let home = tempdir().unwrap();
    probe_file(&home.path().join("jq"), 0o600);
    let output = plan(home.path()).env("PATH", home.path()).output().unwrap();
    let hint = if cfg!(target_os = "macos") {
        "brew install jq"
    } else {
        "sudo apt-get install jq"
    };
    assert_error(output, &format!("jq not found. Run {hint}"));
}

#[test]
fn unset_path_does_not_search_the_current_directory() {
    let home = tempdir().unwrap();
    probe_file(&home.path().join("jq"), 0o700);
    let output = plan(home.path()).output().unwrap();
    assert_error(output, "jq not found");
}
