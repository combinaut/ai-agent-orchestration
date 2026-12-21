//! Usage watcher help and argument diagnostics.
use std::{
    path::Path,
    process::{Command, Output},
};

const USAGE: &str = "usage: orch watch usage [-h] [--loop] [--interval INTERVAL]";

fn run(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_orch"))
        .args(["watch", "usage"])
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("ORCH_HERDR_USAGE_AUTO_REFRESH", "0")
        .output()
        .unwrap()
}

#[test]
fn watcher_help() {
    let home = tempfile::tempdir().unwrap();
    let output = run(home.path(), &["--help"]);
    assert!(output.status.success());
    assert_eq!(output.stderr, b"");
    let help = String::from_utf8(output.stdout).unwrap();
    assert_eq!(help.lines().next(), Some(USAGE));
    assert!(help.contains("--interval INTERVAL"));
}

#[test]
fn watcher_errors() {
    let home = tempfile::tempdir().unwrap();
    for (args, reason) in [
        (&["--bad"][..], "unrecognized arguments: --bad"),
        (
            &["--interval"],
            "argument --interval: expected one argument",
        ),
        (
            &["--interval=bad"],
            "argument --interval: invalid int value: 'bad'",
        ),
        (&["--interval", "4"], "interval must be >= 5"),
    ] {
        let output = run(home.path(), args);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(output.stdout, b"");
        assert_eq!(
            output.stderr,
            format!("{USAGE}\norch watch usage: error: {reason}\n").as_bytes()
        );
    }
}
