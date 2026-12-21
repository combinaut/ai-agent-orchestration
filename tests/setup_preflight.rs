//! Checks executable discovery through the setup command.

use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};

use tempfile::tempdir;

fn probe_file(path: &Path, mode: u32) {
    fs::write(path, "#!/bin/sh\necho Python 3.11.0\n").unwrap();
    fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

fn plan(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_orch"));
    command
        .args(["setup", "plan", "--source"])
        .arg(home)
        .current_dir(home)
        .env_clear()
        .env("HOME", home)
        .env("ORCH_PYTHON_FALLBACKS", "");
    command
}

fn assert_error(output: Output, error: &str) {
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(error), "{stderr}");
}

#[test]
fn slash_paths_work_for_python_override() {
    let home = tempdir().unwrap();
    let bin = home.path().join("bin");
    fs::create_dir(&bin).unwrap();
    probe_file(&bin.join("jq"), 0o700);
    let python = home.path().join("test-python");
    probe_file(&python, 0o700);
    for candidate in [Path::new("./test-python"), &python] {
        let output = plan(home.path())
            .env("PATH", &bin)
            .env("ORCH_PYTHON3", candidate)
            .output()
            .unwrap();
        assert_error(output, "install-paths");
    }
}

#[test]
fn non_executable_jq_does_not_satisfy_preflight() {
    let home = tempdir().unwrap();
    probe_file(&home.path().join("jq"), 0o600);
    let output = plan(home.path()).env("PATH", home.path()).output().unwrap();
    assert_error(output, "jq not found");
}

#[test]
fn unset_path_does_not_search_the_current_directory() {
    let home = tempdir().unwrap();
    probe_file(&home.path().join("jq"), 0o700);
    let output = plan(home.path()).output().unwrap();
    assert_error(output, "jq not found");
}
