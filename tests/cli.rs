//! Checks the orch binary's interface.

#[path = "slot/support.rs"]
mod support;
use std::process::Command;

#[test]
fn version_matches_package() {
    let output = support::output(Command::new(env!("CARGO_BIN_EXE_orch")).arg("--version"));
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        concat!("orch ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
}

#[test]
fn help_lists_version_flag() {
    let output = support::output(Command::new(env!("CARGO_BIN_EXE_orch")).arg("--help"));
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("Usage: orch"));
    assert!(help.contains("--version"));
}

#[test]
fn usage_errors_exit_with_status_two() {
    for args in [&[][..], &["--unknown"], &["unknown"]] {
        let output = support::output(Command::new(env!("CARGO_BIN_EXE_orch")).args(args));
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

fn isolated(alias: Option<&str>) -> Command {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    if let Some(name) = alias {
        cmd.arg0(name);
    }
    cmd.env_clear()
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("PATH", "/usr/bin:/bin");
    cmd
}

#[test]
fn non_utf8_args_exit_with_usage_error() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let home = tempfile::tempdir().unwrap();
    let bad = OsString::from_vec(vec![0xff]);
    let cases: &[(&str, &[&str])] = &[
        ("orch-settings", &[]),
        ("orch-usage", &[]),
        ("ask-user-question", &[]),
        ("github-write", &[]),
        ("orch", &["watch", "usage"]),
    ];
    for &(name, prefix) in cases {
        let alias = (name != "orch").then_some(name);
        let out = isolated(alias)
            .env("HOME", home.path())
            .args(prefix)
            .arg(&bad)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{name}: {out:?}");
    }
}

#[test]
fn sweep_alias_formats_parse_errors_like_subcommand() {
    let home = tempfile::tempdir().unwrap();
    let sub = isolated(None)
        .env("HOME", home.path())
        .args(["sweep", "--bad"])
        .output()
        .unwrap();
    let alias = isolated(Some("orch-sweep"))
        .env("HOME", home.path())
        .arg("--bad")
        .output()
        .unwrap();
    assert_eq!(sub.status.code(), Some(1));
    assert_eq!(alias.status, sub.status);
    let text = String::from_utf8(sub.stderr).unwrap();
    assert!(text.contains("\nUsage:"));
    assert_eq!(
        String::from_utf8(alias.stderr).unwrap(),
        text.replace("orch sweep", "orch-sweep")
    );
}

#[test]
fn aliases_name_the_invoked_command() {
    for name in [
        "orch-agents",
        "orch-sweep",
        "orch-sweep-record",
        "orch-gate",
        "orch-doctor",
        "orch-signal",
        "orch-pane-title",
        "heavy-slot",
        "orch-settings",
        "orch-usage",
        "github-write",
    ] {
        let out = isolated(Some(name)).arg("--help").output().unwrap();
        assert!(out.status.success(), "{name}: {out:?}");
        let help = String::from_utf8(out.stdout).unwrap();
        assert!(
            help.to_lowercase().contains(&format!("usage: {name}")),
            "{help}"
        );
    }
}

#[test]
fn agents_alias_handles_help_and_invalid_flags() {
    let home = tempfile::tempdir().unwrap();
    let help = isolated(Some("orch-agents"))
        .env("HOME", home.path())
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success(), "{help:?}");
    assert!(String::from_utf8_lossy(&help.stdout).contains("Usage:"));
    let bad = isolated(Some("orch-agents"))
        .env("HOME", home.path())
        .arg("--bogus")
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2), "{bad:?}");
}

#[test]
fn ask_help_prints_to_stdout_and_exits_zero() {
    let home = tempfile::tempdir().unwrap();
    for (alias, args) in [
        (None, &["ask", "--help"][..]),
        (None, &["ask", "-h"]),
        (Some("ask-user-question"), &["--help"]),
        (Some("ask-user-question"), &["-h"]),
    ] {
        let out = isolated(alias)
            .env("HOME", home.path())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{alias:?} {args:?}: {out:?}");
        assert_eq!(out.stderr, b"");
        assert!(
            String::from_utf8_lossy(&out.stdout)
                .contains(&format!("usage: {}", alias.unwrap_or("orch ask"))),
            "{out:?}"
        );
    }
}

#[path = "cli/help.rs"]
mod help;
