use super::guide_terminal::shutdown::{saved_phone, signed_in};
use super::{Guide, Home, Popup, fs, setup};
use std::{
    os::unix::fs::PermissionsExt,
    time::{Duration, Instant},
};

#[test]
#[ignore = "Runs in a child with fake service managers"]
fn account() {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    let args = std::env::args_os().skip_while(|s| s != "orch");
    let result = orch::run_setup_fixture(home, env!("CARGO_BIN_EXE_orch").into(), args);
    assert_eq!(result, std::process::ExitCode::SUCCESS);
}

#[path = "background/lifecycle.rs"]
mod lifecycle;

fn fixture(home: &Home) -> subprocess::Exec {
    account_cli(home, std::env::current_exe().unwrap()).arg("remote")
}

fn account_cli(home: &Home, exe: std::path::PathBuf) -> subprocess::Exec {
    subprocess::Exec::cmd(exe)
        .env_clear()
        .env("HOME", home.state("../../..").canonicalize().unwrap())
        .env("PATH", home.state(""))
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("HERDR_SOCKET_PATH", home.state("fake.sock"))
        .args([
            "--ignored",
            "--exact",
            "--nocapture",
            "guided::background::account",
            "--",
            "orch",
        ])
}
fn manage(home: &Home, action: &str) {
    let job = Popup(
        fixture(home)
            .arg(action)
            .stdout(subprocess::Redirection::Null)
            .start()
            .unwrap(),
    );
    let status = job
        .0
        .wait_timeout(Duration::from_secs(20))
        .unwrap()
        .unwrap();
    assert!(status.success(), "manager action failed: {action}");
}

fn managers(home: &Home) {
    for file in ["launchctl", "systemctl"] {
        let path = home.state(file);
        fs::write(
            &path,
            "#!/bin/sh\necho \"$*\" >>\"$HOME/calls\"\n[ \"$1\" != print ]\n",
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
}

fn wait(home: &Home, marker: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !home.run(&["status"]).text.contains(marker) {
        assert!(Instant::now() < deadline, "missing {marker}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn service_survives_quitting_the_guide_and_off_restores_the_proxy() {
    let home = setup();
    managers(&home);
    let cookie = saved_phone(&home);
    keep(&home);
    manage(&home, "restart-background");
    let calls = fs::read_to_string(home.state("../../../calls")).unwrap();
    assert!(calls.contains("kickstart") || calls.contains("restart"));
    let job = Popup(home.orch(&["background"]).start().unwrap());
    wait(&home, "Remote is on");
    assert!(signed_in(&home, cookie));
    let mut window = Guide::start(&home);
    window.wait("q close");
    window.key(b'a');
    window.wait("Tab back");
    window.key(b'\r');
    window.wait("b back");
    window.key(b'q');
    assert_eq!(window.end(), Some(0));
    assert!(home.run(&["status"]).text.contains("Remote is on"));
    assert_eq!(home.run(&["lock-out", "Phone 1"]).code, Some(0));
    assert!(!signed_in(&home, cookie));
    manage(&home, "off");
    assert!(
        job.0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .is_some()
    );
    assert_eq!(
        fs::read_to_string(home.state("proxy")).unwrap().trim(),
        "old"
    );
    assert!(home.run(&["status"]).text.contains("Remote is off"));
}

#[test]
fn delayed_login_and_a_busy_route_recover_without_a_browser() {
    let home = setup();
    managers(&home);
    manage(&home, "on");
    let cli = home.state("tailscale");
    fs::write(&cli,super::FAKE.replace("case \"$*\"",
        "if [ \"$1\" = login ]; then echo login >prompt; fi\nif [ ! -f awake ]; then echo '{}'; exit; fi\ncase \"$*\"")).unwrap();
    let _job = Popup(home.orch(&["background"]).start().unwrap());
    wait(&home, "Cannot read Tailscale status");
    fs::write(home.state("awake"), "").unwrap();
    wait(
        &home,
        "Another service uses the address: http://127.0.0.1:3333",
    );
    assert_eq!(
        fs::read_to_string(home.state("proxy")).unwrap().trim(),
        "old"
    );
    assert!(!home.run(&["status"]).text.contains("waiting for Tailscale"));
    fs::write(home.state("proxy"), "free\n").unwrap();
    wait(&home, "Remote is on");
    assert!(!home.state("prompt").exists());
    assert!(home.state("last-fault").metadata().unwrap().len() <= 2048);
    manage(&home, "off");
}

#[test]
fn restart_after_a_kill_reclaims_the_journal_and_rejects_a_second_server() {
    use rustix::process::{Pid, Signal, kill_process};
    let home = setup();
    managers(&home);
    let mut guide = Guide::open(&home);
    guide.key(b'q');
    assert_eq!(guide.end(), Some(0));
    manage(&home, "on");
    let first = Popup(home.orch(&["background"]).start().unwrap());
    wait(&home, "Remote is on");
    assert_ne!(home.run(&["background"]).code, Some(0));
    let pid = Pid::from_raw(first.0.pid().try_into().unwrap()).unwrap();
    kill_process(pid, Signal::KILL).unwrap();
    assert!(
        first
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .is_some()
    );
    assert!(home.state("route.json").exists());
    let _next = Popup(home.orch(&["background"]).start().unwrap());
    wait(&home, "Remote is on");
    manage(&home, "off");
    assert_eq!(
        fs::read_to_string(home.state("proxy")).unwrap().trim(),
        "old"
    );
    assert!(!home.state("route.json").exists());
}

fn keep(home: &Home) {
    let mut guide = Guide::launch(fixture(home).args(["--port", "0"]));
    guide.select_replace();
    guide.key(b'\r');
    guide.wait("k keep on");
    guide.key(b'k');
    assert_eq!(guide.end(), Some(0));
    assert!(home.state("background.json").exists());
}

#[path = "background/panel.rs"]
mod panel;

#[test]
fn restart_finishes_pending_shutdown_with_a_broken_log() {
    let home = setup();
    managers(&home);
    manage(&home, "on");
    fs::rename(home.state("background.json"), home.state("unregister")).unwrap();
    let log = home.state("log.db");
    fs::write(&log, "broken".repeat(99)).unwrap();
    fs::set_permissions(log, fs::Permissions::from_mode(0o600)).unwrap();
    manage(&home, "restart-background");
    assert!(!home.state("unregister").exists());
    assert!(!home.state("background.json").exists());
}
