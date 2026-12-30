use super::{
    DIRECT, Kit,
    popup::{pause_release_check, start_page, wait_for_check},
    terminal::{Screen, terminal},
};
use std::{fs, io::Write, time::Duration};

fn hold(kit: &Kit, name: &str) -> fs::File {
    let state = kit.file(".orch/state");
    fs::create_dir_all(&state).unwrap();
    let file = fs::File::create(state.join(name)).unwrap();
    file.lock().unwrap();
    file
}

#[test]
fn hook_skips_busy_check() {
    let kit = Kit::new(DIRECT);
    let _held = hold(&kit, "update-check.lock");
    let child = super::terminal::Popup(
        subprocess::Exec::cmd(&kit.exe)
            .args(["update", "hook"])
            .env_clear()
            .env("HOME", kit.dir.path())
            .env("PATH", kit.dir.path())
            .start()
            .unwrap(),
    );
    assert!(
        child
            .0
            .wait_timeout(Duration::from_secs(20))
            .unwrap()
            .unwrap()
            .success()
    );
    assert!(!kit.file("calls").exists());
}

#[test]
fn check_reports_active_apply() {
    let kit = Kit::new(DIRECT);
    let _held = hold(&kit, "update.lock");
    let error = kit.run("check", false);
    assert_eq!(error.stderr, b"orch: An update is already running.\n");
    assert!(!kit.file("calls").exists());
}

#[test]
fn doctor_then_update_shows_offer() {
    let kit = Kit::new(DIRECT);
    pause_release_check(&kit);
    let (mut master, slave) = terminal();
    let child = start_page(&kit, "settings", Some("Doctor"), &slave);
    let mut screen = Screen::ready(&mut master);
    wait_for_check(&kit.file("checking"));
    let probe = kit.file(".orch/state/update.lock");
    fs::rename(&probe, kit.file("doctor-probe")).unwrap();
    master.write_all(b"\x1b[D\x1b[B").unwrap();
    screen.wait_for(&mut master, "Checking for updates...");
    wait_for_check(&probe);
    fs::write(kit.file("release-check"), "").unwrap();
    screen.wait_for(&mut master, "Update now");
    assert_eq!(kit.calls().matches("releases/latest").count(), 2);
    master.write_all(b"\x1b").unwrap();
    assert!(child.0.wait().unwrap().success());
}

#[test]
fn popup_closes_while_waiting_for_a_check() {
    let kit = Kit::new(DIRECT);
    let probe = kit.file(".orch/state/update.lock");
    let _held = hold(&kit, "update-check.lock");
    let (mut master, slave) = terminal();
    let child = start_page(&kit, "update", None, &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "Checking for updates...");
    wait_for_check(&probe);
    master.write_all(b"\x1b").unwrap();
    assert!(
        child
            .0
            .wait_timeout(Duration::from_secs(20))
            .unwrap()
            .unwrap()
            .success()
    );
    assert!(!kit.file("calls").exists());
}

#[test]
fn popup_shows_a_cached_offer_after_check_releases() {
    let kit = Kit::new(DIRECT);
    kit.run("hook", true);
    let probe = kit.file(".orch/state/update.lock");
    fs::rename(&probe, kit.file("hook-probe")).unwrap();
    let held = hold(&kit, "update-check.lock");
    let (mut master, slave) = terminal();
    let child = start_page(&kit, "update", None, &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "Checking for updates...");
    wait_for_check(&probe);
    drop(held);
    screen.wait_for(&mut master, "Update now");
    master.write_all(b"\x1b").unwrap();
    assert!(child.0.wait().unwrap().success());
    assert_eq!(kit.calls().matches("releases/latest").count(), 1);
}

#[test]
fn popup_reports_apply_while_fetch_is_busy() {
    let kit = Kit::new(DIRECT);
    let _apply = hold(&kit, "update.lock");
    let dir = kit.file(".claude/coordinator/update-popup");
    fs::create_dir_all(&dir).unwrap();
    let fetch = fs::File::create(dir.join("update-fetch.lock")).unwrap();
    fetch.lock().unwrap();
    let (mut master, slave) = terminal();
    let child = start_page(&kit, "update", None, &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "An update is already running.");
    master.write_all(b"\x1b").unwrap();
    assert!(child.0.wait().unwrap().success());
    assert!(!kit.file("calls").exists());
}
