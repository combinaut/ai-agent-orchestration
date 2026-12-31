use super::{Duration, FAKE, Guide, fs, setup};
use std::time::Instant;

#[test]
fn closing_the_terminal_restores_the_route_and_stops_the_server() {
    let home = setup();
    let g = Guide::open(&home);
    drop(g.master);
    assert!(
        g.child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .is_some()
    );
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
