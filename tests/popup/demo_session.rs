use super::*;
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

fn demo_child(home: &Path, args: &[&str], slave: &File) -> Popup {
    Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(args)
            .env_clear()
            .env("HOME", home)
            .env("PATH", home)
            .env("TERM", "xterm-256color")
            .env("HERDR_SOCKET_PATH", home.join("fake.sock"))
            .env("HERDR_ENV", "1")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}

fn assert_no_plugin_state(home: &Path) {
    let plugins = home.join(".local/state/herdr/plugins");
    assert!(!plugins.exists(), "unexpected plugin state at {plugins:?}");
}

fn run_demo_keys(home: &Path, keys: &[u8]) {
    let (mut master, slave) = terminal();
    let child = demo_child(home, &["popup", "update", "--demo"], &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "Update now");
    assert_no_plugin_state(home);
    master.write_all(keys).unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert!(child.0.wait_timeout(LIMIT).unwrap().unwrap().success());
    assert_no_plugin_state(home);
}

fn open_popup_while_demo_runs(home: &Path) {
    let open = Command::new(env!("CARGO_BIN_EXE_orch"))
        .args(["update", "open-popup"])
        .env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("HERDR_SOCKET_PATH", home.join("fake.sock"))
        .env("HERDR_ENV", "1")
        .output()
        .unwrap();
    assert!(!open.status.success() && home.join("herdr.log").is_file());
}

#[test]
fn update_demo_skips_session_registration_and_handles_keys() {
    let home = tempfile::tempdir().unwrap();
    let fake_herdr = home.path().join("herdr");
    fs::write(
        &fake_herdr,
        "#!/bin/sh\necho opened >> \"$HOME/herdr.log\"\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&fake_herdr, fs::Permissions::from_mode(0o755)).unwrap();

    run_demo_keys(home.path(), b"r1");
    run_demo_keys(home.path(), b"\x1b");

    let (mut master, slave) = terminal();
    let child = demo_child(home.path(), &["popup", "update", "--demo"], &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "Update now");
    assert_no_plugin_state(home.path());
    open_popup_while_demo_runs(home.path());

    master.write_all(b"u").unwrap();
    screen.wait_for(&mut master, "Updated.");
    master.write_all(b"\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert!(child.0.wait_timeout(LIMIT).unwrap().unwrap().success());
    assert!(
        !home
            .path()
            .join(".claude/coordinator/update-popup")
            .exists()
    );
}

#[test]
fn todo_demo_skips_session_registration() {
    let home = tempfile::tempdir().unwrap();
    let (mut master, slave) = terminal();
    let child = demo_child(home.path(), &["todo", "--demo"], &slave);
    Screen::ready(&mut master);
    assert_no_plugin_state(home.path());
    master.write_all(b"\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert!(child.0.wait_timeout(LIMIT).unwrap().unwrap().success());
    assert_no_plugin_state(home.path());
}
