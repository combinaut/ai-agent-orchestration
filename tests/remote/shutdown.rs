use super::{Duration, FAKE, Guide, fs, setup};
use std::{net::TcpStream, time::Instant};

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
    assert!(prompt.contains("Name of your phone"));
    assert!(prompt.contains("This name appears in the Safety list."));
    g.key(b'\r');
    g.wait("new code");
    let sessions = home.state("sessions.json");
    fs::remove_file(&sessions).unwrap();
    g.key(b'q');
    assert_eq!(g.end(), Some(0));
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
    assert!(!home.state("route.json").exists());
    assert!(sessions.exists(), "quit writes the latest session state");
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
    g.key(b'q');
    assert!(
        g.child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .is_some()
    );
    assert!(home.state("route.json").exists());
}
