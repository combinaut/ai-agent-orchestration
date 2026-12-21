//! Checks the orch binary's interface.

use std::process::Command;

#[test]
fn version_matches_package() {
    let output = Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        concat!("orch ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
}

#[test]
fn help_lists_version_flag() {
    let output = Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("Usage: orch"));
    assert!(help.contains("--version"));
}

#[test]
fn usage_errors_exit_with_status_two() {
    for args in [&[][..], &["--unknown"], &["unknown"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_orch"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(output.stdout, b"");
        assert_ne!(output.stderr, b"");
    }
}

#[test]
fn review_watch_options_accept_either_order() {
    for args in [["--interval", "1", "watch"], ["watch", "--interval", "1"]] {
        let result = std::process::Command::new(env!("CARGO_BIN_EXE_orch"))
            .arg("reviews")
            .args(args)
            .arg("--help")
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
}
