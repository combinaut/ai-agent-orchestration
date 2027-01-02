use super::{Guide, fs, setup};

#[test]
fn used_name_stays_at_step_one() {
    let home = setup();
    fs::write(
        home.state("devices.json"),
        crate::DEVICES
            .replace("localhost", "mac.demo.ts.net")
            .replace("Phone 1", "My device"),
    )
    .unwrap();
    let mut g = Guide::open(&home);
    g.key(b'a');
    let name = g.wait("1 of 3");
    assert!(name.contains("My device 2"));
    for key in b"my device\r" {
        g.key(*key);
    }
    assert!(g.wait("in use").contains("1 of 3"));
    g.key(b'T');
    g.key(b'\r');
    g.wait("2 of 3");
}

#[test]
fn narrow_guide_shows_links_for_both_steps() {
    use rustix::termios::{Winsize, tcsetwinsize};
    let home = setup();
    let mut guide = Guide::open(&home);
    tcsetwinsize(
        &guide.slave,
        Winsize {
            ws_row: 29,
            ws_col: 44,
            ws_xpixel: 0,
            ws_ypixel: 0,
        },
    )
    .unwrap();
    guide.key(b'a');
    guide.wait("1 of 3");
    guide.key(b'\r');
    guide.wait("https://tailscale.com/download/ios");
    guide.key(b'\r');
    guide.wait("https://mac.demo.ts.net/pair");
}

#[test]
fn device_name_keeps_only_interior_spaces() {
    let home = setup();
    let mut guide = Guide::open(&home);
    guide.key(b'a');
    guide.wait("1 of 3");
    for key in b"  My iPad  \r" {
        guide.key(*key);
    }
    guide.wait("2 of 3");
    guide.key(b'\t');
    assert!(guide.wait("1 of 3").contains("› My iPad▏"));
}
