use super::*;

fn expired(args: &[&str], paused: bool) {
    let home = setup();
    fs::write(home.state("health"), "Ready").unwrap();
    fs::set_permissions(home.state("health"), fs::Permissions::from_mode(0o600)).unwrap();
    let (mut guide, mut peer, _lock) = connect(&home, args);
    if !args.is_empty() {
        assert_eq!(request(&mut peer), "View");
        reply(&mut peer, "Waiting", None);
    }
    guide.wait("a add a device");
    guide.key(b'a');
    guide.wait("1 of 3");
    guide.key(b'T');
    guide.key(b'\r');
    guide.wait("2 of 3");
    drop(peer);
    fs::remove_file(home.state("ui")).unwrap();
    if paused {
        guide.key(b'\r');
        guide.wait("The connection paused. Press Enter to get your code.");
    }
    let socket = UnixListener::bind(home.state("ui")).unwrap();
    socket.set_nonblocking(true).unwrap();
    guide.key(b'\r');
    let mut peer = accept(&socket);
    assert_eq!(request(&mut peer)["Issue"], "T");
    reply(&mut peer, "Waiting", Some("sample"));
    assert_eq!(request(&mut peer), "View");
    reply(&mut peer, "Waiting", None);
    guide.wait(if args.is_empty() {
        "n new code"
    } else {
        "Tap Create passkey"
    });
    guide.key(b'q');
    assert_eq!(guide.end(), Some(0));
}

#[test]
fn idle_popup_resumes_pairing() {
    expired(&["--popup"], false);
}

#[test]
fn idle_attached_guide_resumes_pairing() {
    expired(&[], false);
}

#[test]
fn paused_popup_keeps_the_name_for_enter() {
    expired(&["--popup"], true);
}

#[test]
fn paused_attached_guide_keeps_the_name_for_enter() {
    expired(&[], true);
}

#[test]
fn pairing_starts_only_after_the_device_setup_step() {
    let home = setup();
    fs::write(home.state("health"), "Ready").unwrap();
    fs::set_permissions(home.state("health"), fs::Permissions::from_mode(0o600)).unwrap();
    let (mut panel, mut peer, _lock) = service(&home);
    assert_eq!(request(&mut peer), "View");
    reply(&mut peer, "Waiting", None);
    panel.wait("a add a device");
    panel.key(b'a');
    panel.wait("Name of your device");
    panel.key(b'\r');
    panel.wait("Already there? Enter");
    peer.set_nonblocking(true).unwrap();
    assert_eq!(
        peer.read(&mut [0; 1]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    peer.set_nonblocking(false).unwrap();
    panel.key(b'\r');
    assert_eq!(request(&mut peer), "View");
    reply(&mut peer, "Waiting", None);
    assert_eq!(request(&mut peer)["Issue"], "My device");
    reply(&mut peer, "Waiting", Some("sample"));
    assert_eq!(request(&mut peer), "View");
    reply(&mut peer, "Registered", None);
    panel.wait("Add to Home Screen");
    panel.key(27);
    assert_eq!(request(&mut peer), "Cancel");
    reply(&mut peer, "Registered", None);
    panel.key(b'q');
    assert_eq!(panel.end(), Some(0));
    assert!(home.state("background.json").exists());
}
