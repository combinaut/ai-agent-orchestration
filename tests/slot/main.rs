//! Checks `orch slot` with real jobs, next to the old heavy-slot.

mod admission;
mod compatibility;
mod jobs;
mod legacy_reclaim;
mod sandbox;
mod signals;
mod support;
mod taker;

#[test]
fn linked_command_and_config() {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        process::Command,
    };
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let bin = d.join("heavy-slot");
    symlink(env!("CARGO_BIN_EXE_orch"), d.join("hop")).unwrap();
    symlink("hop", &bin).unwrap();
    let mut cmd = Command::new(bin);
    cmd.current_dir(d).env_clear().env("HOME", d).arg("count");
    let out = support::output(&mut cmd);
    assert!(out.status.success());
    assert_eq!(out.stdout, b"0\n");
    fs::create_dir(d.join("sealed")).unwrap();
    fs::set_permissions(d.join("sealed"), fs::Permissions::from_mode(0o000)).unwrap();
    for file in ["missing/file", "bare", ".", "sealed/missing/file"] {
        let out = support::output(
            cmd.env("ORCH_CONFIG", file)
                .env("ORCH_HEAVY_SLOTS_MAX", "8"),
        );
        assert_eq!(out.status.code(), Some(78));
        assert!(String::from_utf8_lossy(&out.stderr).contains("not a regular file"));
    }
    fs::set_permissions(d.join("sealed"), fs::Permissions::from_mode(0o700)).unwrap();
}
