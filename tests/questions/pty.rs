use super::{
    OPEN, ORCH, Path, fixture, fs, read,
    terminal::{Popup, Screen, picture, restored, terminal},
};
use rustix::{
    process::{Pid, Signal, kill_process},
    termios::tcgetattr,
};
use std::{fs::File, io::Write, time::Duration};
use subprocess::Exec;

fn start(d: &Path, slave: &File, fail: &str) -> Popup {
    let cmd = Exec::cmd(ORCH)
        .args(["popup", "questions"])
        .arg(d.join("why.md"));
    spawn(d, slave, fail, cmd)
}

fn spawn(d: &Path, slave: &File, fail: &str, cmd: Exec) -> Popup {
    Popup(
        cmd.env_clear()
            .env("HOME", d)
            .env("PATH", d)
            .env("TERM", "xterm-256color")
            .env("ROWS", OPEN)
            .env("FAIL", fail)
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}

pub(super) fn run_pane_command(d: &Path, command: &str) {
    let (mut master, slave) = terminal();
    let child = spawn(d, &slave, "", Exec::cmd("/bin/sh").args(["-c", command]));
    drop(slave);
    let screen = picture(&mut master, b"\x1b[?2026l");
    assert!(screen.contains("why"), "{screen:?}");
    let out = super::command(d, true)
        .env("ROWS", OPEN)
        .args(["why", "why.md"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(73));
    master.write_all(b"\x03").unwrap();
    exit(&child, 0);
}
fn exit(child: &Popup, code: u32) {
    assert_eq!(
        child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap()
            .code(),
        Some(code)
    );
}
fn interact(d: &Path, keys: &[u8], fail: &str) {
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    master.write_all(b"1q").unwrap();
    let child = start(d, &slave, fail);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "answer");
    master.write_all(keys).unwrap();
    if !fail.is_empty() {
        let marker = if fail == "feed" { "changed." } else { "open." };
        screen.wait_for(&mut master, marker);
        master.write_all(b"\x03").unwrap();
    }
    picture(&mut master, b"\x1b[?1049l");
    exit(&child, 0);
    restored(&slave, &before);
}

#[test]
fn bursts() {
    let root = fixture();
    let d = root.path();
    std::os::unix::fs::symlink("/usr/bin/false", d.join("mdcat")).unwrap();
    fs::write(d.join("why.md"), "# Why\n## Options\n1. A\n2. B").unwrap();
    interact(d, b"\x031", "");
    assert!(!d.join("why.answer").exists());
    interact(d, b"q921\x03", "");
    assert_eq!(read(d, "why.answer"), "2 \"B\"\n");
    interact(d, b"taX\x7fb\x1b[<0;3;4Mc\r\x03", "");
    assert_eq!(read(d, "why.answer"), "abc\n");
    interact(d, b"\x1b[<2;3;3M\x1b[<0;3;4M1\x03", "");
    assert_eq!(read(d, "why.answer"), "2 \"B\"\n");
}
#[test]
fn reminders_and_dismiss() {
    let root = fixture();
    let d = root.path();
    interact(d, b"r1", "feed");
    assert!(!d.join("why.remind").exists());
    let feed = d.join(".claude/coordinator/watchers/prod-context");
    fs::create_dir_all(&feed).unwrap();
    interact(d, b"rd2d", "close");
    assert!(!d.join("why.remind").exists());
    assert!(d.join("why.md").exists());
    assert_failed_close_silent(d, &feed);
    interact(d, b"rt0m\r\x7f\x7f3h\r1", "");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let delta = read(d, "why.remind").trim().parse::<f64>().unwrap() - now;
    assert!((10790.0..=10800.0).contains(&delta));
    assert!(!d.join("why.answer").exists());
    interact(d, b"d", "");
    assert!(!d.join("why.md").exists());
    assert!(!d.join("why.remind").exists());
    let lines = read(&feed, "coordinator-feed.log");
    assert!(lines.contains(" answers: REMIND why "));
    assert!(lines.ends_with(" answers: DISMISSED why (start)\n"));
}
#[test]
fn termination() {
    let root = fixture();
    for signal in [Signal::TERM, Signal::HUP] {
        let (mut master, slave) = terminal();
        let before = tcgetattr(&slave).unwrap();
        let child = start(root.path(), &slave, "");
        picture(&mut master, b"\x1b[?2026l");
        kill_process(
            Pid::from_raw(child.0.pid().try_into().unwrap()).unwrap(),
            signal,
        )
        .unwrap();
        picture(&mut master, b"\x1b[?1049l");
        exit(&child, 143);
        restored(&slave, &before);
    }
}

#[test]
fn closed_pane() {
    let root = fixture();
    let (mut master, slave) = terminal();
    let child = start(root.path(), &slave, "");
    picture(&mut master, b"\x1b[?2026l");
    drop(master);
    exit(&child, 143);
}

#[test]
fn stop_while_waiting_for_answer_lock() {
    let root = fixture();
    let (mut master, slave) = terminal();
    let child = start(root.path(), &slave, "");
    picture(&mut master, b"\x1b[?2026l");
    let lock = File::create(root.path().join(".answers.lock")).unwrap();
    lock.lock().unwrap();
    master.write_all(b"1").unwrap();
    kill_process(
        Pid::from_raw(child.0.pid().try_into().unwrap()).unwrap(),
        Signal::TERM,
    )
    .unwrap();
    exit(&child, 143);
    assert!(!root.path().join("why.answer").exists());
}

#[test]
fn option_answers() {
    let root = fixture();
    let d = root.path();
    fs::write(d.join("why.md"), "## Options\n1. say \"hi\"\n2. A  B  \n").unwrap();
    interact(d, b"5\x03", "");
    assert!(!d.join("why.answer").exists());
    interact(d, b"2\x03", "");
    assert_eq!(read(d, "why.answer"), "2 \"A B\"\n");
    interact(d, b"1\x03", "");
    assert_eq!(read(d, "why.answer"), "1 \"say \"hi\"\"\n");
    fs::write(d.join("why.md"), "Why?").unwrap();
    interact(d, b"7\x03", "");
    assert_eq!(read(d, "why.answer"), "7\n");
}

fn assert_failed_close_silent(d: &Path, feed: &Path) {
    interact(d, b"d", "close");
    assert!(d.join("why.md").exists());
    let log = feed.join("coordinator-feed.log");
    let content = fs::read_to_string(&log).unwrap_or_default();
    assert!(content.is_empty(), "failed close wrote feed: {content:?}");
}
