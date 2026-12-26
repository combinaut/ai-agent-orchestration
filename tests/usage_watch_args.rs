//! Usage watcher help, looping, and argument diagnostics.
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
    time::{Duration, Instant},
};

fn run(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_orch"))
        .args(["watch", "usage"])
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("ORCH_HERDR_USAGE_AUTO_REFRESH", "0")
        .output()
        .unwrap()
}

#[test]
fn watcher_help_and_flags() {
    let home = tempfile::tempdir().unwrap();
    let output = run(home.path(), &["--help"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stderr, b"");
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("Usage: orch watch"), "{help}");
    assert!(help.contains("--once"), "{help}");
    assert!(help.contains("--interval"), "{help}");
    assert!(
        help.contains("Cycle and check always run one batch"),
        "{help}"
    );
    assert!(
        run(home.path(), &["--interval", "3", "--once"])
            .status
            .success()
    );
}

#[test]
fn watcher_errors() {
    let home = tempfile::tempdir().unwrap();
    for args in [
        &["--bad"][..],
        &["--interval"],
        &["--interval=bad"],
        &["--interval", "0"],
        &["--once", "--loop"],
    ] {
        let output = run(home.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert_eq!(output.stdout, b"");
        assert_ne!(output.stderr, b"");
    }
}

#[test]
fn failed_usage_pass_retries_only_in_loop() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join(".claude/coordinator/usage-cache.json")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_orch"));
    command
        .env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("ORCH_WATCHERS_SERVICE", "0")
        .args(["watch", "usage"]);
    let once = command.arg("--once").output().unwrap();
    assert_eq!(once.status.code(), Some(73), "{once:?}");
    let log = home.join("errors");
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("ORCH_WATCHERS_SERVICE", "0")
        .args(["watch", "usage", "--interval", "1"])
        .stderr(fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let count = wait_for_passes(&log, &mut child, deadline, &["watch", "usage"]);
    let _ = child.kill();
    child.wait().unwrap();
    assert!(count >= 2);
    assert!(fs::read_to_string(log).unwrap().contains("usage:"));
}

#[test]
fn usage_watch_loops_by_default_and_accepts_loop_with_state_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let fake_codex = home.join("codex");
    fs::write(
        &fake_codex,
        "#!/bin/sh\necho pass >> \"$HOME/passes\"\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&fake_codex, fs::Permissions::from_mode(0o700)).unwrap();
    let fake_agy = home.join("agy");
    fs::write(&fake_agy, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&fake_agy, fs::Permissions::from_mode(0o700)).unwrap();
    let state_dir = home.join("wstate");
    let state = state_dir.to_str().unwrap();
    assert_loops(home, &["watch", "usage", "--interval", "1"]);
    assert_loops(
        home,
        &[
            "watch",
            "usage",
            "--loop",
            "--interval",
            "1",
            "--state-dir",
            state,
        ],
    );
}

fn assert_loops(home: &Path, args: &[&str]) {
    let passes = home.join("passes");
    let _ = fs::remove_file(&passes);
    let mut child = Command::new(env!("CARGO_BIN_EXE_orch"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let count = wait_for_passes(&passes, &mut child, deadline, args);
    let blocked = args.contains(&"--state-dir").then(|| {
        run(
            home,
            &[
                "--once",
                "--state-dir",
                home.join("wstate").to_str().unwrap(),
            ],
        )
    });
    let _ = rustix::process::kill_process(
        rustix::process::Pid::from_child(&child),
        rustix::process::Signal::TERM,
    );
    let _ = child.wait();
    if let Some(output) = blocked {
        assert!(!output.status.success(), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("a usage watcher is already running"),
            "{output:?}"
        );
    }
    assert!(count >= 2, "expected loop for {args:?}, got {count} passes");
}

fn wait_for_passes(
    passes: &Path,
    child: &mut std::process::Child,
    deadline: Instant,
    args: &[&str],
) -> usize {
    while Instant::now() < deadline {
        let count = fs::read_to_string(passes).map_or(0, |s| s.lines().count());
        if count >= 2 {
            return count;
        }
        assert!(
            child.try_wait().unwrap().is_none(),
            "orch {args:?} exited early"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    fs::read_to_string(passes).map_or(0, |s| s.lines().count())
}
