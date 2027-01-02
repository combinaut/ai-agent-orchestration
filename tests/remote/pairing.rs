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
