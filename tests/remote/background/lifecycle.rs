use super::{Home, Popup, account_cli, fs, keep, manage, managers, saved_phone, setup, wait};
use std::{
    io::{Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
    time::{Duration, Instant},
};

fn running(home: &Home) -> Popup {
    managers(home);
    keep(home);
    let job = Popup(home.orch(&["background"]).start().unwrap());
    wait(home, "Remote is on");
    job
}

fn request(home: &Home, body: &[u8]) -> (UnixStream, u64) {
    let mut peer = UnixStream::connect(home.state("ui")).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    peer.write_all(&u16::try_from(body.len()).unwrap().to_be_bytes())
        .unwrap();
    peer.write_all(body).unwrap();
    let mut size = [0; 2];
    peer.read_exact(&mut size).unwrap();
    let mut reply = vec![0; usize::from(u16::from_be_bytes(size))];
    peer.read_exact(&mut reply).unwrap();
    let view: serde_json::Value = serde_json::from_slice(&reply).unwrap();
    (peer, view["Ok"]["remaining"].as_u64().unwrap())
}

#[test]
fn hanging_up_cancels_pairing() {
    let home = setup();
    let _job = running(&home);
    let (peer, remaining) = request(&home, br#"{"Issue":"Tablet"}"#);
    assert!(remaining > 0);
    drop(peer);
    assert_eq!(request(&home, br#""View""#).1, 0);
    manage(&home, "off");
}

fn until(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !ready() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn miss_on_demand(home: &Home) {
    let fake = super::super::FAKE.replace(
        "case \"$*\"",
        r#"
if [ "$1" = status ] && [ -f miss ]; then
  echo x >> attempts
  exit 1
fi
case "$*""#,
    );
    fs::write(home.state("tailscale"), fake).unwrap();
}

#[test]
fn serve_survives_two_misses_and_recovers_after_three() {
    let home = setup();
    miss_on_demand(&home);
    let _job = running(&home);
    let pid = || fs::read_to_string(home.state("pid")).unwrap();
    let first = pid();
    let attempts = || {
        fs::read_to_string(home.state("attempts"))
            .unwrap_or_default()
            .lines()
            .count()
    };
    fs::write(home.state("miss"), "").unwrap();
    until(|| attempts() >= 2);
    assert!(
        rustix::process::test_kill_process(
            rustix::process::Pid::from_raw(first.trim().parse().unwrap()).unwrap()
        )
        .is_ok()
    );
    until(|| attempts() >= 3);
    until(|| !home.run(&["status"]).text.contains("Remote is on"));
    fs::remove_file(home.state("miss")).unwrap();
    wait(&home, "Remote is on");
    assert_ne!(pid(), first);
    manage(&home, "off");
}

fn removed(home: &Home) {
    assert!(!home.state("background.json").exists());
    for file in [
        "Library/LaunchAgents/orch.remote.plist",
        ".config/systemd/user/orch.remote.service",
    ] {
        assert!(!home.state(&format!("../../../{file}")).exists());
    }
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
    assert!(!home.state("route.json").exists());
}

#[test]
fn uninstall_stops_background_and_restores_the_proxy() {
    let home = setup();
    let _job = running(&home);
    fs::create_dir_all(home.state("../../setup")).unwrap();
    fs::write(
        home.state("../../setup/install.json"),
        r#"{"links":{},"files":{},"services":[],"plugins":{},"blocks":{}}"#,
    )
    .unwrap();
    let status = account_cli(&home, std::env::current_exe().unwrap())
        .args(["uninstall", "--yes"])
        .join()
        .unwrap();
    assert!(status.success());
    removed(&home);
}

#[path = "update.rs"]
mod update;

#[test]
fn renamed_mac_needs_background_off_before_setup() {
    let home = setup();
    managers(&home);
    manage(&home, "on");
    fs::write(
        home.state("tailscale"),
        super::super::FAKE.replace("mac.demo", "other.demo"),
    )
    .unwrap();
    let _job = Popup(home.orch(&["background"]).start().unwrap());
    wait(&home, "Tailscale changed");
    assert!(home.run(&["status"]).text.contains("orch remote off"));
    manage(&home, "off");
}
