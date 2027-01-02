use super::*;

#[test]
fn outside_herdr() {
    let home = setup();
    let output = home
        .orch(&["--open-popup"])
        .env("HERDR_SOCKET_PATH", "")
        .capture()
        .unwrap();
    assert!(output.stderr_str().contains("Open Remote inside Herdr"));
}

#[test]
fn switch_and_restart() {
    let home = setup();
    managers(&home);
    let mut g = Guide::open(&home);
    g.stop_sharing();
    assert_eq!(g.end(), Some(0));
    let mut panel = Guide::launch(fixture(&home).arg("--popup"));
    panel.wait("s start sharing");
    panel.key(b's');
    panel.wait("s stop sharing");
    assert!(home.state("background.json").exists());
    let calls = home.state("../../../calls");
    let first = fs::metadata(&calls).unwrap().len();
    panel.key(b'r');
    panel.wait("Starting Remote");
    panel.key(b's');
    panel.wait("Stop sharing? All devices are signed out.");
    assert!(fs::metadata(calls).unwrap().len() > first);
    assert!(home.state("background.json").exists());
    panel.key(b'n');
    panel.wait("r restart");
    assert!(home.state("background.json").exists());
    panel.key(b's');
    panel.wait("Stop sharing? All devices are signed out.");
    panel.key(b'y');
    panel.wait("Remote is off");
    assert!(!home.state("background.json").exists());
    panel.key(b'q');
    assert_eq!(panel.end(), Some(0));
}

#[test]
fn pair_and_remove() {
    let home = setup();
    managers(&home);
    let cookie = saved_phone(&home);
    keep(&home);
    let _job = Popup(home.orch(&["background"]).start().unwrap());
    wait(&home, "Remote is on");
    let mut panel = Guide::launch(fixture(&home).arg("--popup").env("NO_COLOR", "1"));
    panel.wait("signed in");
    panel.key(b'a');
    panel.wait("Tab back");
    panel.key(b'\r');
    let install = panel.wait("Already there? Enter");
    assert!(install.contains("user@example.org"));
    assert!(!install.contains("/pair"));
    panel.key(b'\r');
    panel.wait("https://mac.demo.ts.net/pair");
    camera(panel.screen());
    panel.key(b'b');
    panel.wait("Already there? Enter");
    panel.key(27);
    panel.wait("x lock out");
    panel.key(b'x');
    panel.wait("Lock out Phone 1?");
    panel.key(b'n');
    panel.wait("x lock out");
    assert!(signed_in(&home, cookie));
    panel.key(b'x');
    panel.wait("Lock out Phone 1?");
    panel.key(b'y');
    panel.wait("No devices");
    assert!(!signed_in(&home, cookie));
    panel.key(b'q');
    assert_eq!(panel.end(), Some(0));
    manage(&home, "off");
}

#[test]
fn tailscale_needs_attention() {
    for (state, hint) in [
        ("Stopped", "Open Tailscale"),
        ("NeedsLogin", "Sign in to Tailscale"),
    ] {
        let home = setup();
        fs::write(
            home.state("tailscale"),
            super::super::FAKE.replace("Running", state),
        )
        .unwrap();
        let mut panel = Guide::launch(home.orch(&["--popup"]));
        panel.wait(hint);
        panel.key(b'q');
        assert_eq!(panel.end(), Some(0));
        assert!(!home.state("background.json").exists());
    }
}

fn fake_herdr(home: &Home) {
    let fake = home.state("herdr");
    fs::write(
        &fake,
        r#"#!/bin/sh
[ "$5" = combinaut.remote ] || exit 1
echo "${9#*=}" > "$HOME/.orch/state/remote/token"
echo '{}'
"#,
    )
    .unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn herdr_opens_one_window() {
    let home = setup();
    fake_herdr(&home);
    let opener = Popup(home.orch(&["--open-popup"]).start().unwrap());
    let until = Instant::now() + Duration::from_secs(5);
    let token = loop {
        let text = fs::read_to_string(home.state("token")).unwrap_or_default();
        if text.trim().len() == 32 {
            break text;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(10));
    };
    let mut panel = Guide::launch(
        home.orch(&["--popup"])
            .env("ORCH_REMOTE_POPUP_TOKEN", token.trim()),
    );
    panel.wait("Remote is off");
    assert!(
        opener
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap()
            .success()
    );
    fs::remove_file(home.state("token")).unwrap();
    assert_eq!(home.run(&["--open-popup"]).code, Some(0));
    assert!(!home.state("token").exists());
    panel.key(b'q');
    assert_eq!(panel.end(), Some(0));
}

fn camera(screen: &vt100::Screen) {
    for paper in [0, 255] {
        let image = raster(screen, paper);
        let mut scanner = quircs::Quirc::default();
        let mut found = scanner
            .identify(440, 224, &image)
            .flatten()
            .filter_map(|c| c.decode().ok());
        assert!(found.any(|qr| qr.payload == b"https://mac.demo.ts.net/pair"));
    }
}

#[path = "input.rs"]
mod input;

fn raster(screen: &vt100::Screen, paper: u8) -> Vec<u8> {
    let mut image = Vec::new();

    for i in 0..28_u16 * 8 * 110 {
        let (x, y) = (i % 110, i / 110);
        let cell = screen.cell(y / 8, x).unwrap();
        let ink = matches!(
            (cell.contents(), y % 8),
            ("█", _) | ("▀", 0..4) | ("▄", 4..)
        );
        let color = if ink { cell.fgcolor() } else { cell.bgcolor() };
        let value = match color {
            vt100::Color::Rgb(r, _, _) => r,
            _ if ink => 255 - paper,
            _ => paper,
        };
        image.extend([value; 4]);
    }
    image
}

#[path = "confirmed.rs"]
mod confirmed;
