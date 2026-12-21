//! Terminal lifecycle of the settings popup.
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::{FdFlags, fcntl_setfd},
    process::{Pid, Signal, kill_process},
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    termios::{LocalModes, Winsize, tcgetattr, tcsetwinsize},
};
use std::{
    ffi::OsStr,
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::unix::ffi::OsStrExt,
    path::Path,
    time::{Duration, Instant},
};
use subprocess::{Exec, Job};

const LIMIT: Duration = Duration::from_secs(5);

struct Popup(Job);

impl Drop for Popup {
    fn drop(&mut self) {
        if self.0.poll().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn terminal() -> (File, File) {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    fcntl_setfd(&master, FdFlags::CLOEXEC).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let name = ptsname(&master, Vec::new()).unwrap();
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .open(OsStr::from_bytes(name.as_bytes()))
        .unwrap();
    tcsetwinsize(
        &slave,
        Winsize {
            ws_row: 28,
            ws_col: 110,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    (master.into(), slave)
}

fn picture(master: &mut File, marker: &[u8]) -> String {
    let start = Instant::now();
    let mut screen = Vec::new();
    while !screen.windows(marker.len()).any(|w| w == marker) {
        let timeout = LIMIT
            .checked_sub(start.elapsed())
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(
            poll(&mut [PollFd::new(&*master, PollFlags::IN)], Some(&timeout)).unwrap(),
            1
        );
        let mut buf = [0; 8192];
        let n = master.read(&mut buf).unwrap();
        assert!(n > 0 && screen.len() < 1 << 20);
        screen.extend_from_slice(&buf[..n]);
    }
    String::from_utf8_lossy(&screen).into_owned()
}

#[derive(Clone, Copy)]
enum Action {
    Save,
    Hangup,
    Send(Signal),
}

fn launch(home: &Path, slave: &File) -> Popup {
    Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(["popup", "settings"])
            .env_clear()
            .env("HOME", home)
            .env("TERM", "xterm-256color")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}

fn exercise(action: Action, home: &Path) {
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    master.write_all(b"q").unwrap();
    let child = launch(home, &slave);
    let first = picture(&mut master, b"\x1b[?2026l");
    assert!(first.contains("Status line"));
    match action {
        Action::Save => master.write_all(b" sq").unwrap(),
        Action::Send(sig) => kill_process(
            Pid::from_raw(child.0.pid().try_into().unwrap()).unwrap(),
            sig,
        )
        .unwrap(),
        Action::Hangup => {
            drop(master);
            assert_eq!(
                child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
                Some(143)
            );
            return;
        }
    }
    let last = picture(&mut master, b"\x1b[?1049l");
    let expected = if matches!(action, Action::Save) {
        assert!(last.contains("Saved status"));
        0
    } else {
        143
    };
    assert_eq!(
        child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
        Some(expected)
    );
    restored(&slave, &before);
}

fn restored(slave: &File, before: &rustix::termios::Termios) {
    let after = tcgetattr(slave).unwrap();
    assert_eq!(
        before.local_modes - LocalModes::PENDIN,
        after.local_modes - LocalModes::PENDIN
    );
    assert_eq!(before.input_modes, after.input_modes);
    assert_eq!(before.output_modes, after.output_modes);
    assert_eq!(before.control_modes, after.control_modes);
}

#[test]
fn terminal_restoration_and_pane_loss() {
    let home = tempfile::tempdir().unwrap();
    for action in [
        Action::Send(Signal::TERM),
        Action::Send(Signal::HUP),
        Action::Hangup,
        Action::Save,
    ] {
        exercise(action, home.path());
    }
    let config = std::fs::read_to_string(home.path().join(".claude/orchestration.toml")).unwrap();
    assert!(config.contains("blocks = [\"context\", \"repo\""));
}
