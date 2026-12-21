use super::{
    DIRECT, Kit, script,
    terminal::{Popup, picture, restored, terminal},
};
use rustix::termios::tcgetattr;
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    time::Duration,
};
use subprocess::Exec;
const STATE: &str = ".claude/coordinator/update-popup/update.json";

fn start(kit: &Kit, page: &str, slave: &fs::File) -> Popup {
    Popup(
        Exec::cmd(&kit.exe)
            .args(["popup", page])
            .env_clear()
            .env("HOME", kit.dir.path())
            .env("PATH", kit.dir.path())
            .env("TERM", "xterm-256color")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}

fn interact(kit: &Kit, page: &str, keys: &[u8], wait: Option<&[u8]>) {
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    let child = start(kit, page, &slave);
    picture(&mut master, b"\x1b[?2026l");
    if page == "settings" {
        master.write_all(b"\x1b[D\x1b[D").unwrap();
    }
    picture(&mut master, b"Update now");
    master.write_all(keys).unwrap();
    if let Some(marker) = wait {
        picture(&mut master, marker);
        master.write_all(b"q").unwrap();
    }
    picture(&mut master, b"\x1b[?1049l");
    assert!(
        child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap()
            .success()
    );
    restored(&slave, &before);
}

#[test]
fn tab_applies_without_notifying() {
    let kit = Kit::new(DIRECT);
    interact(&kit, "settings", b"u", Some(b"reopen"));
    assert!(kit.calls().ends_with("refreshed\n"));
    assert!(!kit.file(".claude/coordinator/notes.md").exists());
}

#[test]
fn popup_records_completion() {
    let kit = Kit::new(DIRECT);
    interact(&kit, "update", b"u", Some(b"reopen"));
    let notes = fs::read_to_string(kit.file(".claude/coordinator/notes.md")).unwrap();
    assert!(notes.contains("orch updated to v99.0.0: 2 changes"));
}

#[test]
fn typed_reminder_then_dismissal() {
    let kit = Kit::new(DIRECT);
    interact(&kit, "update", b"rt30m\r", None);
    let path = kit.file(STATE);
    let due = fs::read_to_string(path.with_extension("remind"))
        .unwrap()
        .parse::<f64>()
        .unwrap();
    let now = jiff::Timestamp::now().as_duration().as_secs_f64();
    assert!((1750.0..=1800.0).contains(&(due - now)));
    interact(&kit, "update", b"q", None);
    assert!(!path.with_extension("remind").exists());
    let data: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(data["dismissed_sha"], "v99.0.0");
}

fn watch(kit: &Kit, enabled: bool) -> bool {
    Command::new(&kit.exe)
        .env_clear()
        .env("HOME", kit.dir.path())
        .env("PATH", kit.dir.path())
        .env("HERDR_ENV", "1")
        .env("HERDR_SOCKET_PATH", "fixture")
        .env("ORCH_HERDR_UPDATE_POPUP", if enabled { "1" } else { "0" })
        .args(["watch", "update"])
        .output()
        .unwrap()
        .status
        .success()
}

#[test]
fn disabled_and_backed_off_checks() {
    let kit = Kit::new(DIRECT);
    script(
        &kit.file("herdr"),
        "if [ \"$1\" != plugin ]; then exit 1; fi; echo opened >> \"$HOME/calls\"\nexit 1",
    );
    assert!(watch(&kit, false));
    assert!(!kit.file("calls").exists());
    let hook = kit.run("hook", true);
    assert!(String::from_utf8_lossy(&hook.stdout).contains("v99.0.0"));
    assert!(!watch(&kit, true));
    assert!(watch(&kit, true));
    assert_eq!(kit.calls().matches("releases/latest").count(), 1);
    assert_eq!(kit.calls().matches("opened").count(), 1);
}

#[test]
fn popup_waits_for_an_in_flight_hook_check() {
    let kit = Kit::new(DIRECT);
    script(
        &kit.file("curl"),
        &format!(
            r#": > "$HOME/checking"
/bin/sleep 2
{}"#,
            super::CURL
        ),
    );
    let hook = kit.command("hook").stdout(Stdio::piped()).spawn().unwrap();
    for _ in 0..100 {
        if kit.file("checking").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(kit.file("checking").exists());

    let (mut master, slave) = terminal();
    let child = start(&kit, "update", &slave);
    let first = picture(&mut master, b"Checking for updates");
    assert!(!first.contains("is up to date"));
    assert!(hook.wait_with_output().unwrap().status.success());
    let result = picture(&mut master, b"Update now");
    assert!(!result.contains("is up to date"));
    master.write_all(b"q").unwrap();
    assert!(child.0.wait().unwrap().success());
    assert_eq!(kit.calls().matches("releases/latest").count(), 1);
}
