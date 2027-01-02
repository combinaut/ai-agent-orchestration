use super::*;

#[test]
fn slow_status_does_not_block_first_paint_or_exit() {
    for key in [b'q', 27] {
        slow_status(key);
    }
}

fn slow_status(key: u8) {
    let home = setup();
    fs::write(
        home.state("tailscale"),
        "#!/bin/sh\necho $$ >>$HOME/.orch/state/remote/calls\nexec /bin/sleep 4\n",
    )
    .unwrap();
    let start = Instant::now();
    let mut panel = Guide::launch(home.orch(&["--popup"]));
    assert!(start.elapsed() < Duration::from_secs(2));
    panel.wait("Checking…");
    while !home.state("calls").exists() {
        assert!(start.elapsed() < Duration::from_secs(2));
        std::thread::yield_now();
    }
    for _ in 0..32 {
        panel.key(b'?');
    }
    panel.key(key);
    assert_eq!(panel.end(), Some(0));
    assert!(start.elapsed() < Duration::from_secs(2));
    let calls = fs::read_to_string(home.state("calls")).unwrap();
    let pid = rustix::process::Pid::from_raw(calls.trim().parse().unwrap()).unwrap();
    assert_eq!(
        rustix::process::test_kill_process(pid),
        Err(rustix::io::Errno::SRCH)
    );
}

#[test]
fn unknown_keys_do_not_delay_close() {
    let home = setup();
    let mut panel = Guide::launch(home.orch(&["--popup"]));
    panel.wait("Remote is off");
    let start = Instant::now();
    for _ in 0..4 {
        panel.key(b'?');
    }
    panel.key(b'q');
    assert_eq!(panel.end(), Some(0));
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn busy_guide_waits_for_a_key() {
    let home = setup();
    let lock = fs::File::create(home.state("window.lock")).unwrap();
    lock.set_permissions(fs::Permissions::from_mode(0o600))
        .unwrap();
    lock.lock().unwrap();
    let mut panel = Guide::launch(home.orch(&["--popup"]));
    panel.wait("Close the other Remote window first.");
    panel.key(b' ');
    assert_eq!(panel.end(), Some(0));
}

use std::{
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
};

fn service(home: &Home) -> (Guide, UnixStream, fs::File) {
    use rustix::fs::{FlockOperation, fcntl_lock};
    let lock = fs::File::create(home.state("instance.lock")).unwrap();
    lock.set_permissions(fs::Permissions::from_mode(0o600))
        .unwrap();
    fcntl_lock(&lock, FlockOperation::NonBlockingLockExclusive).unwrap();
    fs::write(home.state("background.json"), "{}").unwrap();
    let socket = UnixListener::bind(home.state("ui")).unwrap();
    socket.set_nonblocking(true).unwrap();
    let panel = Guide::launch(home.orch(&["--popup"]));
    let until = Instant::now() + Duration::from_secs(3);
    let peer = loop {
        if let Ok((peer, _)) = socket.accept() {
            break peer;
        }
        assert!(Instant::now() < until);
        std::thread::yield_now();
    };
    peer.set_nonblocking(false).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    (panel, peer, lock)
}

#[test]
fn stalled_service_does_not_block_close() {
    let home = setup();
    let (mut panel, mut peer, _lock) = service(&home);
    peer.read_exact(&mut [0; 2]).unwrap();
    let start = Instant::now();
    panel.key(b'q');
    assert_eq!(panel.end(), Some(0));
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn only_the_first_action_waits_for_status() {
    let home = setup();
    fs::write(home.state("tailscale"), "#!/bin/sh\nexec /bin/sleep 4\n").unwrap();
    let mut panel = Guide::launch(home.orch(&["--popup"]));
    panel.wait("Checking…");
    panel.key(b'x');
    panel.key(b'a');
    panel.wait("Lock out Phone 1?");
    panel.key(b'q');
    assert_eq!(panel.end(), Some(0));
}

#[test]
fn local_read_error_keeps_the_panel_open() {
    let home = setup();
    fs::write(home.state("devices.json"), "{").unwrap();
    let mut panel = Guide::launch(home.orch(&["--popup"]));
    panel.wait("Cannot read Remote");
    panel.key(b'q');
    assert_eq!(panel.end(), Some(0));
}

fn request(peer: &mut UnixStream) -> serde_json::Value {
    let mut header = [0; 2];
    peer.read_exact(&mut header).unwrap();
    let mut body = vec![0; u16::from_be_bytes(header) as usize];
    peer.read_exact(&mut body).unwrap();
    serde_json::from_slice(&body).unwrap()
}

fn reply(peer: &mut UnixStream, stage: &str, code: Option<&str>) {
    let view = serde_json::json!({"Ok": {
        "origin": "https://mac.demo.ts.net", "login": "user@example.org",
        "progress": {"page": false, "wrong": false, "stage": stage},
        "remaining": 300, "percent": 0, "expired": false, "activity": [], "code": code
    }});
    let body = serde_json::to_vec(&view).unwrap();
    peer.write_all(&u16::try_from(body.len()).unwrap().to_be_bytes())
        .unwrap();
    peer.write_all(&body).unwrap();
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
