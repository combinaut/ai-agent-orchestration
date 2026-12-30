use super::*;
use rustix::process::test_kill_process;
use signal_hook::consts::SIGTERM;
use std::{fs, sync::atomic::Ordering, time::Instant};

fn client() -> Client {
    Client {
        dir: "unused".into(),
        path: "unused".into(),
        cancel: std::sync::Arc::default(),
    }
}
fn shell(script: &str, dir: &Path) -> Exec {
    Exec::cmd("/bin/sh")
        .env_clear()
        .cwd(dir)
        .args(["-c", script])
        .stdin(Redirection::Null)
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Pipe)
        .setpgid()
}
fn assert_gone(dir: &Path) {
    let raw = fs::read_to_string(dir.join("pid")).unwrap();
    let pid = Pid::from_raw(raw.trim().parse().unwrap()).unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    while test_kill_process(pid).is_ok() {
        assert!(Instant::now() < end, "{pid} still running");
        std::thread::yield_now();
    }
}

#[test]
fn output_and_process_deadlines_cover_background_children() {
    for (script, timeout) in [
        (
            "exec >/dev/null 2>&1; echo $$ >pid; exec /bin/sleep 5",
            true,
        ),
        ("/bin/sleep 5 & echo $! >pid; wait", true),
        (
            "/bin/sleep 5 >/dev/null 2>&1 & echo $! >pid; echo ok",
            false,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let result = client().execute(shell(script, dir.path()), super::super::now().after(0.35));
        if timeout {
            assert!(matches!(result, Err(Error::Deadline(_))));
        } else {
            assert_eq!(result.unwrap().stdout, b"ok\n");
        }
        assert_gone(dir.path());
    }
}
#[test]
fn detached_output_writer_cannot_hold_the_reader() {
    for tail in ["wait", "exit 0"] {
        let dir = tempfile::tempdir().unwrap();
        let script = format!(
            r#"/usr/bin/perl -e '
                setpgrp(0,0) or die;
                open(F,">pid.tmp") or die;
                print F $$;
                close F or die;
                rename "pid.tmp", "pid" or die;
                sleep 5
            ' & {tail}"#
        );
        let start = Instant::now();
        let result = client().execute(shell(&script, dir.path()), super::super::now().after(0.4));
        let elapsed = start.elapsed();
        wait_for_pid(dir.path());
        let raw = fs::read_to_string(dir.path().join("pid")).unwrap();
        let pid = Pid::from_raw(raw.parse().unwrap()).unwrap();
        let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
        assert!(matches!(result, Err(Error::Deadline(_))));
        assert!(elapsed < Duration::from_secs(2));
    }
}

fn wait_for_pid(dir: &Path) {
    let start = Instant::now();
    while !dir.join("pid").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "child did not publish its pid"
        );
        std::thread::yield_now();
    }
}

fn cancel_running(client: &Client, dir: &Path) {
    wait_for_pid(dir);
    client
        .cancel
        .store(SIGTERM.try_into().unwrap(), Ordering::Release);
}
#[test]
fn cancellation_during_launch_and_post_stops_registered_group() {
    let dir = tempfile::tempdir().unwrap();
    let client = client();
    let cmd = shell("echo $$ >pid; exec /bin/sleep 5", dir.path());
    let deadline = super::super::now().after(5.);
    let result = std::thread::scope(|scope| {
        scope.spawn(|| cancel_running(&client, dir.path()));
        client.execute(cmd, deadline)
    });
    assert!(matches!(result, Err(Error::Signal(n)) if i32::from(n) == SIGTERM));
    assert_gone(dir.path());
}
#[test]
fn cancellation_at_registration_reaps_the_new_child() {
    let dir = tempfile::tempdir().unwrap();
    let client = client();
    let deadline = super::super::now().after(5.);
    client
        .cancel
        .store(SIGTERM.try_into().unwrap(), Ordering::Release);
    let pending = shell("exec /bin/sleep 5", dir.path()).start().unwrap();
    let pid = Pid::from_raw(i32::try_from(pending.pid()).unwrap()).unwrap();
    assert!(matches!(
        client.registered(pending, deadline),
        Err(Error::Signal(n)) if i32::from(n) == SIGTERM
    ));
    assert!(test_kill_process(pid).is_err());
    let rejected = client.execute(shell("touch unexpected", dir.path()), deadline);
    assert!(matches!(rejected, Err(Error::Signal(n)) if i32::from(n) == SIGTERM));
    assert!(!dir.path().join("unexpected").exists());
}

#[test]
fn oversized_github_output_stops_at_the_download_limit() {
    let dir = tempfile::tempdir().unwrap();
    let cmd = shell("/usr/bin/head -c 33554433 /dev/zero", dir.path());
    let error = client()
        .execute(cmd, super::super::now().after(10.))
        .err()
        .unwrap();
    assert_eq!(error.to_string(), "oversized GitHub response");
}
