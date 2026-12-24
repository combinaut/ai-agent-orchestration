//! Refresh admission and shutdown with a blocked provider.
#[path = "support/terminal.rs"]
mod terminal;
use rustix::{
    process::{Pid, Signal, kill_process},
    termios::tcgetattr,
};
use std::{fs, io::Write, os::unix::fs::PermissionsExt, time::Duration};
use subprocess::Exec;
use terminal::{Popup, picture, restored, terminal};

#[test]
fn refresh_burst_runs_one_collector_and_hangup_restores_terminal() {
    let home = tempfile::tempdir().unwrap();
    install_probe(home.path());
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    let child = launch(home.path(), &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(b"rrrrrrrrrrrrrrrrrr2").unwrap();
    screen.wait_for(&mut master, "Running");
    let calls = home.path().join("calls");
    wait_for_probe(&calls);
    let pid = Pid::from_raw(child.0.pid().try_into().unwrap()).unwrap();
    kill_process(pid, Signal::HUP).unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert_eq!(
        child
            .0
            .wait_timeout(Duration::from_secs(4))
            .unwrap()
            .unwrap()
            .code(),
        Some(143)
    );
    restored(&slave, &before);
    assert_eq!(fs::read_to_string(calls).unwrap(), "called\n");
}

fn launch(home: &std::path::Path, slave: &fs::File) -> Popup {
    Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .arg("usage")
            .env_clear()
            .env("HOME", home)
            .env("PATH", home)
            .env("TERM", "xterm-256color")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}

fn install_probe(home: &std::path::Path) {
    let probe = home.join("codex");
    fs::write(
        &probe,
        "#!/bin/sh\necho called >> \"$HOME/calls\"\nexec /bin/sleep 20\n",
    )
    .unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o700)).unwrap();
}

fn wait_for_probe(calls: &std::path::Path) {
    for _ in 0..100 {
        if calls.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
