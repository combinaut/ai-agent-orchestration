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
    g.key(b'q');
    assert_eq!(g.end(), Some(0));
    let mut panel = Guide::launch(fixture(&home).arg("--popup"));
    panel.wait("Remote is off");
    panel.key(b' ');
    panel.wait("r restart");
    assert!(home.state("background.json").exists());
    let calls = home.state("../../../calls");
    let first = fs::metadata(&calls).unwrap().len();
    panel.key(b'r');
    panel.wait("Starting Remote");
    panel.key(b' ');
    panel.wait("sign in again");
    assert!(fs::metadata(calls).unwrap().len() > first);
    assert!(home.state("background.json").exists());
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
    let mut panel = Guide::launch(fixture(&home).arg("--popup"));
    panel.wait("signed in");
    panel.key(b'a');
    panel.wait("Tab back");
    panel.key(b'\r');
    panel.wait("https://mac.demo.ts.net/pair");
    panel.key(b'b');
    panel.wait("x lock out");
    panel.key(b'x');
    panel.wait("Lock out Phone 1?");
    assert!(signed_in(&home, cookie));
    panel.key(b'y');
    panel.wait("No phones");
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
