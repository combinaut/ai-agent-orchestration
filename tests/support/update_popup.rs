use super::{
    DIRECT, Kit, script,
    terminal::{Popup, Screen, picture, restored, terminal},
};
use rustix::termios::tcgetattr;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use subprocess::Exec;
const STATE: &str = ".claude/coordinator/update-popup/update.json";

pub(super) fn start(kit: &Kit, page: &str, slave: &fs::File) -> Popup {
    let start = (page == "settings").then_some("Update");
    start_page(kit, page, start, slave)
}

pub(super) fn start_page(kit: &Kit, page: &str, start: Option<&str>, slave: &fs::File) -> Popup {
    Popup(
        Exec::cmd(&kit.exe)
            .args(["popup", page])
            .args(start)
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

fn interact(kit: &Kit, page: &str, keys: &[u8], wait: Option<&str>) {
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    let child = start(kit, page, &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "Update now");
    master.write_all(keys).unwrap();
    if let Some(marker) = wait {
        screen.wait_for(&mut master, marker);
        master.write_all(b"\x1b").unwrap();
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
fn settings_update_applies_without_notifying() {
    let kit = Kit::new(DIRECT);
    interact(&kit, "settings", b"u", Some("reopen"));
    assert!(kit.calls().ends_with("refreshed\n"));
    assert!(!kit.file(".claude/coordinator/notes.md").exists());
}

#[test]
fn settings_update_explains_how_to_retry() {
    let kit = Kit::new(DIRECT);
    script(&kit.file("download"), "exit 1");
    interact(&kit, "settings", b"u", Some("reopen"));
}

#[test]
fn popup_records_completion() {
    let kit = Kit::new(DIRECT);
    interact(&kit, "update", b"u", Some("reopen"));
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
    interact(&kit, "update", b"\x1b", None);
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

pub(super) fn pause_release_check(kit: &Kit) {
    script(
        &kit.file("curl"),
        &format!(
            r#": > "$HOME/checking"
end=$(( $(/bin/date +%s) + 20 ))
while [ ! -e "$HOME/release-check" ]; do
    [ -d "$HOME" ] && [ "$(/bin/date +%s)" -lt "$end" ] || exit 1
    /bin/sleep 0.05
done
{}"#,
            super::CURL
        ),
    );
}

pub(super) fn wait_for_check(checking: &Path) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !checking.exists() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "release check did not start");
        std::thread::park_timeout(remaining.min(Duration::from_millis(10)));
    }
}

#[test]
fn popup_waits_for_an_in_flight_hook_check() {
    let kit = Kit::new(DIRECT);
    pause_release_check(&kit);
    let hook = kit.command("hook").stdout(Stdio::piped()).spawn().unwrap();
    wait_for_check(&kit.file("checking"));
    let (mut master, slave) = terminal();
    let child = start(&kit, "update", &slave);
    let mut screen = Screen::ready(&mut master);
    let first = screen.wait_for(&mut master, "Checking for updates");
    assert!(!first.contains("is up to date"));
    fs::write(kit.file("release-check"), "").unwrap();
    assert!(hook.wait_with_output().unwrap().status.success());
    let result = screen.wait_for(&mut master, "Update now");
    assert!(!result.contains("is up to date"));
    master.write_all(b"\x1b").unwrap();
    assert!(child.0.wait().unwrap().success());
    assert_eq!(kit.calls().matches("releases/latest").count(), 1);
}

#[test]
fn escape_while_waiting_for_advice_does_not_dismiss() {
    let kit = Kit::new(DIRECT);
    script(&kit.file("claude"), "/bin/sleep 5\n");
    let (mut master, slave) = terminal();
    let child = start(&kit, "update", &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "Checking model and tool updates");
    master.write_all(b"u\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert!(
        child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap()
            .success()
    );
    let path = kit.file(STATE);
    if path.exists() {
        let data: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert!(data["dismissed_sha"].is_null(), "{data}");
    }
}
