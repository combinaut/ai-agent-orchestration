//! The commands of the remote server, run on localhost with a temporary home.
#[path = "remote/flood.rs"]
mod flood;
#[path = "remote/guided.rs"]
mod guided;
#[path = "remote/home.rs"]
mod home;
#[path = "remote/mailbox.rs"]
mod mailbox;
#[path = "support/terminal.rs"]
mod terminal;
use flood::Flood;
use home::{DEVICES, Home};
use rustix::process::Signal;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use subprocess::Redirection;

fn events(home: &Path) -> Vec<String> {
    let db = rusqlite::Connection::open(home).unwrap();
    let mut rows = db.prepare("SELECT event FROM events ORDER BY id").unwrap();
    let rows = rows.query_map([], |row| row.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

#[test]
fn off_without_a_server_succeeds() {
    let home = Home::new();
    let off = home.run(&["off"]);
    assert_eq!(off.code, Some(0), "{}", off.text);
}

#[test]
fn off_ends_the_server_and_a_new_one_can_start() {
    let home = Home::new();
    for _ in 0..2 {
        let server = home.start("Open http");
        let off = home.run(&["off"]);
        assert_eq!(off.code, Some(0), "{}", off.text);
        assert!(server.has_ended());
    }
    let expected = ["started", "stopped", "started", "stopped"];
    assert_eq!(events(&home.state("log.db")), expected);
}

#[test]
fn off_forgets_kept_sessions_also_without_a_server() {
    let home = Home::new();
    let server = home.start("Open http");
    let file = home.state("sessions.json");
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(home.run(&["off"]).code, Some(0));
    assert!(server.has_ended() && !file.exists());
    fs::write(&file, "kept").unwrap();
    assert_eq!(home.run(&["off"]).code, Some(0));
    assert!(!file.exists());
}

#[test]
fn an_unknown_time_to_stay_signed_in_stops_the_start() {
    let home = Home::new();
    let settings = home.state("../../settings.toml");
    fs::write(settings, "remote.stay_signed_in = \"for ever\"\n").unwrap();
    let server = home.start("known: 5 minutes");
    assert!(server.has_ended());
    assert!(!home.state("sessions.json").exists());
}

#[test]
fn off_ends_a_hung_server() {
    let home = Home::new();
    let server = home.start("Open http");
    server.signal(Signal::STOP);
    let off = home.run(&["off"]);
    assert_eq!(off.code, Some(0), "{}", off.text);
    assert!(server.has_ended());
    assert_eq!(events(&home.state("log.db")), ["started", "stopped"]);
}

#[test]
fn off_works_while_300_clients_reconnect() {
    let home = Home::new();
    let server = home.start("\r\n");
    let flood = Flood::start(&server.shown);
    let off = home.run(&["off"]);
    let clients = flood.stop();
    assert_eq!(off.code, Some(0), "{}", off.text);
    assert!(off.text.contains("The server is off."), "{}", off.text);
    assert!(server.has_ended());
    assert!(clients >= 300, "{clients}");
}

#[test]
fn off_works_with_broken_files() {
    let home = Home::with_a_phone();
    let server = home.start("Open http");
    fs::write(home.state("log.db"), "broken".repeat(99)).unwrap();
    fs::write(home.state("devices.json"), "broken").unwrap();
    let off = home.run(&["off"]);
    assert_eq!(off.code, Some(0), "{}", off.text);
    assert!(server.has_ended());
}

#[test]
fn a_second_server_is_refused_and_the_first_stays() {
    let home = Home::new();
    let first = home.start("Open http");
    let second = home.start("already running");
    assert!(second.has_ended());
    assert!(first.process.0.poll().is_none());
    assert_eq!(events(&home.state("log.db")), ["started"]);
}

#[test]
fn closing_the_terminal_or_control_c_stops_the_server() {
    let home = Home::new();
    for signal in [Signal::INT, Signal::HUP] {
        let server = home.start("Open http");
        server.signal(signal);
        assert!(server.has_ended());
        assert_eq!(events(&home.state("log.db")).last().unwrap(), "stopped");
    }
}

#[test]
fn no_code_without_a_terminal() {
    let home = Home::new();
    let refused = home.run(&["--local", "--port", "0", "--add", "Phone 2"]);
    assert_eq!(refused.code, Some(1), "{}", refused.text);
    assert!(refused.text.contains("terminal"), "{}", refused.text);
    assert!(!home.state("log.db").exists());
}

#[test]
fn no_code_into_a_file() {
    let home = Home::new();
    let (_screen, keyboard) = terminal::terminal();
    let refused = home.run_with(
        Redirection::File(keyboard),
        &["--local", "--port", "0", "--add", "Phone 2"],
    );
    assert_eq!(refused.code, Some(1), "{}", refused.text);
    assert!(refused.text.contains("terminal"), "{}", refused.text);
    assert!(!home.state("log.db").exists());
}

#[test]
fn the_mac_shows_how_to_get_a_new_code() {
    let server = Home::new().start_with(&["--add", "Phone 2"], "start again with --add");
    assert!(server.shown.contains("Pairing code: "), "{}", server.shown);
}

#[test]
fn devices_are_listed_and_locked_out_once() {
    let home = Home::with_a_phone();
    let listed = home.run(&["devices"]);
    assert_eq!(listed.code, Some(0));
    assert!(listed.text.contains("Phone 1"), "{}", listed.text);
    assert!(listed.text.contains("1970-01-01"), "{}", listed.text);
    let first = home.run(&["lock-out", "phone 1"]);
    assert_eq!(first.code, Some(0), "{}", first.text);
    assert_eq!(events(&home.state("log.db")), ["locked out"]);
    let again = home.run(&["lock-out", "Phone 1"]);
    assert_eq!(again.code, Some(1), "{}", again.text);
    assert!(!home.run(&["devices"]).text.contains("Phone 1"));
}

#[test]
fn unsaved_lock_out_says_so() {
    let home = Home::with_a_phone();
    fs::create_dir(home.state("devices.json.tmp")).unwrap();
    let failed = home.run(&["lock-out", "Phone 1"]);
    assert_eq!(failed.code, Some(1));
    assert!(failed.text.contains("NOT locked out"), "{}", failed.text);
    assert!(failed.text.contains("orch remote off"), "{}", failed.text);
    let saved = fs::read_to_string(home.state("devices.json")).unwrap();
    assert_eq!(saved, DEVICES);
}

#[test]
fn lock_out_works_with_a_broken_log() {
    let home = Home::with_a_phone();
    let log = home.state("log.db");
    fs::write(&log, "broken".repeat(99)).unwrap();
    fs::set_permissions(log, fs::Permissions::from_mode(0o600)).unwrap();
    let done = home.run(&["lock-out", "Phone 1"]);
    assert_eq!(done.code, Some(0), "{}", done.text);
    assert!(!home.run(&["devices"]).text.contains("Phone 1"));
}

#[test]
fn status_and_update_leave_background_off_until_enabled() {
    let home = Home::new();
    let status = home.run(&["status"]);
    assert_eq!(status.code, Some(0));
    assert!(status.text.contains("Remote is off"));
    assert_eq!(home.run(&["restart-background"]).code, Some(0));
    assert_eq!(home.run(&["background"]).code, Some(0));
    assert!(!home.state("background.json").exists());
}
