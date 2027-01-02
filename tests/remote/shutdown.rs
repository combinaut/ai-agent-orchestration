use super::{Duration, FAKE, Guide, Home, PermissionsExt, fs, setup};
use std::{net::TcpStream, time::Instant};
use tower_sessions::session::Id;

#[test]
fn back_from_name_and_code_keeps_remote_on() {
    let home = setup();
    let mut g = Guide::open(&home);
    g.key(b'a');
    g.wait("Tab back");
    g.key(b'I');
    g.key(b'\r');
    g.wait("Already there? Enter");
    g.key(b'\t');
    assert!(g.wait("Name of your device").contains("› I"));
    g.key(b'\r');
    g.wait("Already there? Enter");
    g.key(b'\r');
    g.wait("new code");
    g.key(b'b');
    g.wait("Already there? Enter");
    g.key(27);
    g.wait("Keep this window open");
    g.key(b'a');
    g.wait("Tab back");
    g.key(b'\t');
    g.wait("Keep this window open");
    g.stop_sharing();
    assert_eq!(g.end(), Some(0));
}

#[test]
fn guide_asks_before_replacement_and_restores_on_quit() {
    let home = setup();
    fs::remove_file(home.state("devices.json")).unwrap();
    let mut g = Guide::start(&home);
    g.wait("Keep it");
    g.key(b'\r');
    g.select_replace();
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
    g.key(b'\r');
    let prompt = g.wait("Enter accept");
    assert!(prompt.contains("Name of your device"));
    assert!(prompt.contains("Choose a name you’ll recognize in the Safety list."));
    g.key(b'\r');
    let install = g.wait("Already there? Enter");
    assert!(install.contains("user@example.org"));
    assert!(!install.contains("/pair"));
    g.key(b'\r');
    g.wait("new code");
    g.stop_sharing();
    assert_eq!(g.end(), Some(0));
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
    assert!(!home.state("route.json").exists());
}

#[test]
fn closing_the_terminal_restores_the_route_and_stops_the_server() {
    let home = setup();
    let g = Guide::open(&home);
    let port = fs::read_to_string(home.state("url")).unwrap();
    let address = ("127.0.0.1", port.trim().parse::<u16>().unwrap());
    drop(TcpStream::connect(address).unwrap());
    drop(g.master);
    assert!(
        g.child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .is_some()
    );
    assert!(TcpStream::connect(address).is_err());
    assert!(!home.state("route.json").exists());
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
}

#[test]
fn quit_interrupts_a_stalled_route_check() {
    let home = setup();
    let mut g = Guide::open(&home);
    fs::write(
        home.state("tailscale"),
        FAKE.replace("case", "echo ready >busy\nexec /bin/sleep 60\ncase"),
    )
    .unwrap();
    let until = Instant::now() + Duration::from_secs(6);
    while !home.state("busy").exists() {
        assert!(Instant::now() < until);
        std::thread::yield_now();
    }
    g.stop_sharing();
    assert!(
        g.child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .is_some()
    );
    assert!(home.state("route.json").exists());
}

pub(in crate::guided) fn saved_phone(home: &Home) -> Id {
    use rustix::time::{ClockId, clock_gettime};
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::time::SystemTime;

    #[cfg(target_os = "macos")]
    let clock = ClockId::Monotonic;
    #[cfg(not(target_os = "macos"))]
    let clock = ClockId::Boottime;
    let calendar = SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let devices: Value = serde_json::from_str(crate::DEVICES).unwrap();
    let id = Id::default();
    let saved = json!({
        "version": 1,
        "written": {"calendar": calendar, "machine": clock_gettime(clock).tv_sec},
        "sessions": [{
            "key": hex::encode(Sha256::digest(id.0.to_le_bytes())),
            "device": devices["devices"][0]["id"],
            "idle": 0,
            "limit": 3600
        }]
    });
    let file = home.state("sessions.json");
    fs::write(&file, saved.to_string()).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
    id
}

pub(in crate::guided) fn signed_in(home: &Home, id: Id) -> bool {
    use std::io::{Read, Write};

    let port = fs::read_to_string(home.state("url")).unwrap();
    let mut stream =
        TcpStream::connect(("127.0.0.1", port.trim().parse::<u16>().unwrap())).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(stream, "GET /api/session HTTP/1.1\r\nHost: mac.demo.ts.net\r\nTailscale-User-Login: user@example.org\r\nSec-Fetch-Site: none\r\nCookie: __Host-orch={id}\r\n\r\n").unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    let session: serde_json::Value = serde_json::from_str(body).unwrap();
    session["signed_in"] == true
}

#[test]
fn quit_keeps_the_phone_signed_in_across_a_restart() {
    let home = setup();
    let cookie = saved_phone(&home);
    let mut guide = Guide::open(&home);
    assert!(signed_in(&home, cookie));
    fs::remove_file(home.state("sessions.json")).unwrap();
    guide.stop_sharing();
    assert_eq!(guide.end(), Some(0));

    let mut restarted = Guide::open(&home);
    assert!(signed_in(&home, cookie));
    restarted.stop_sharing();
    assert_eq!(restarted.end(), Some(0));
}

impl Guide {
    pub(in crate::guided) fn stop_sharing(&mut self) {
        self.key(b'q');
        self.wait("Stop sharing?");
        self.key(b'y');
    }
}

#[test]
fn foreground_stop_requires_y() {
    let home = setup();
    let mut g = Guide::open(&home);
    for key in [27, b'q'] {
        g.key(key);
        g.wait("Stop sharing? All devices are signed out.");
        g.key(b'\r');
        g.key(27);
        g.wait("Keep this window open");
    }
    g.key(b'q');
    g.wait("Stop sharing?");
    g.key(b'y');
    assert_eq!(g.end(), Some(0));
}

#[test]
fn foreground_keys_name_the_immediate_stop() {
    let home = setup();
    let mut guide = Guide::open(&home);
    let screen = guide.wait("q or Esc switch off");
    assert!(screen.contains("Ctrl-C stop immediately"));
    guide.key(3);
    assert_eq!(guide.end(), Some(0));
}
