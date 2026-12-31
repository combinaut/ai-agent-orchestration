use super::{
    Home,
    terminal::{Popup, Screen, terminal},
};
use std::{fs, io::Write, os::unix::fs::PermissionsExt, time::Duration};

const FAKE: &str = r#"#!/bin/sh
cd "$HOME/.orch/state/remote" || exit 1
case "$*" in
'status --json') echo '{"BackendState":"Running","Self":{"DNSName":"mac.demo.ts.net.","UserID":1},"User":{"1":{"LoginName":"user@example.org"}},"Peer":{"p":{"OS":"iOS","Online":true,"UserID":1}},"CertDomains":["mac.demo.ts.net"]}' ;;
'serve status --json')
read -r target < proxy
if [ "$target" = live ]; then read -r url <url; read -r pid <pid; kill -0 "$pid" 2>/dev/null || target=free; fi
[ "$target" = live ] && echo '{"Foreground":{"one":{"TCP":{"443":{"HTTPS":true}},"Web":{"mac.demo.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:'"$url"'"}}}}}}}' && exit
[ "$target" = old ] && echo '{"TCP":{"443":{"HTTPS":true}},"Web":{"mac.demo.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:3333"}}}}}' && exit
echo '{}' ;;
'serve --https=443 off') echo free >proxy ;;
'serve --bg --https=443 http://127.0.0.1:3333') echo old >proxy ;;
'serve --https=443 http://127.0.0.1:'*) echo "${3##*:}" >url; echo $$ >pid; echo live >proxy; exec /bin/sleep 60 ;;
*) exit 1 ;;
esac
"#;

#[test]
fn guide_requires_a_terminal_and_rejects_manual_identity() {
    let home = Home::new();
    assert!(home.run(&[]).text.contains("terminal"));
    assert_eq!(
        home.run(&["--host", "mac.demo.ts.net", "--login", "user@example.org"])
            .code,
        Some(2)
    );
}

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
    g.wait("Name of this device");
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

#[path = "guide_terminal.rs"]
mod guide_terminal;
use guide_terminal::{Guide, setup};

#[test]
fn back_from_name_and_code_keeps_remote_on() {
    let home = setup();
    let mut g = Guide::open(&home);
    for code in [false, true] {
        g.key(b'a');
        g.wait("Tab back");
        if code {
            g.key(b'\r');
            g.wait("b back");
            g.key(b'b');
        } else {
            g.key(b'\t');
        }
        g.wait("Keep this window open");
    }
    g.key(b'q');
    assert_eq!(g.end(), Some(0));
}

#[test]
fn a_changed_login_stops_before_serving() {
    let home = setup();
    let mut g = Guide::start(&home);
    g.select_replace();
    fs::write(
        home.state("tailscale"),
        FAKE.replace("user@example", "other@example"),
    )
    .unwrap();
    g.key(b'\r');
    assert_eq!(g.end(), Some(1));
    assert!(!home.state("pid").exists());
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
}

#[test]
fn both_recovery_commands_explain_how_to_handle_a_renamed_mac() {
    let home = setup();
    let journal = home.state("route.json");
    fs::write(
        &journal,
        r#"{"host":"old.demo.ts.net","port":4433,"previous":null}"#,
    )
    .unwrap();
    fs::set_permissions(&journal, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(home.state("proxy"), "free\n").unwrap();
    let off = home.run(&["off"]);
    assert_eq!(off.code, Some(1));
    assert!(off.text.contains("old.demo.ts.net"), "{}", off.text);
    let (mut master, slave) = terminal();
    let same = || slave.try_clone().unwrap();
    let child = Popup(
        home.orch(&[])
            .stdin(same())
            .stdout(same())
            .stderr(same())
            .start()
            .unwrap(),
    );
    drop(slave);
    super::terminal::picture(&mut master, b"old.demo.ts.net");
    assert_eq!(child.0.wait().unwrap().code(), Some(1));
    assert!(journal.exists());
}

#[test]
fn a_null_device_on_stdout_refuses_the_guide() {
    let home = setup();
    let (mut master, slave) = terminal();
    let child = Popup(
        home.orch(&[])
            .stdin(slave.try_clone().unwrap())
            .stderr(slave)
            .stdout(subprocess::Redirection::Null)
            .start()
            .unwrap(),
    );
    super::terminal::picture(&mut master, b"needs a terminal");
    assert_eq!(child.0.wait().unwrap().code(), Some(1));
}

#[test]
fn a_lost_route_reopens_only_when_free() {
    let home = setup();
    let mut g = Guide::open(&home);
    for state in ["free", "old"] {
        fs::write(home.state("proxy"), format!("{state}\n")).unwrap();
        g.wait("route changed");
        g.key(b'r');
        if state == "old" {
            g.wait("in use");
            assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
            fs::write(home.state("proxy"), "free\n").unwrap();
            g.key(b'r');
        }
        g.wait("Remote is on");
    }
    g.key(b'q');
    assert_eq!(g.end(), Some(0));
}

#[test]
fn serve_exit_is_detected_even_with_stale_status() {
    let home = setup();
    let fake = FAKE.replace("kill -0 \"$pid\" 2>/dev/null || target=free", ":");
    fs::write(home.state("tailscale"), fake).unwrap();
    let mut g = Guide::open(&home);
    let pid = fs::read_to_string(home.state("pid")).unwrap();
    let pid = rustix::process::Pid::from_raw(pid.trim().parse().unwrap()).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
    g.wait("Serve stopped");
    fs::write(home.state("proxy"), "free\n").unwrap();
    g.key(b'r');
    g.wait("Remote is on");
    fs::write(home.state("tailscale"), FAKE).unwrap();
    g.key(b'q');
    assert_eq!(g.end(), Some(0));
}

#[test]
fn reopen_requires_the_same_login() {
    let home = setup();
    let mut g = Guide::open(&home);
    fs::write(home.state("proxy"), "free\n").unwrap();
    g.wait("route changed");
    fs::write(
        home.state("tailscale"),
        FAKE.replace("user@example", "other@example"),
    )
    .unwrap();
    g.key(b'r');
    g.wait("Tailscale changed");
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "free\n");
    g.key(b'q');
    assert_eq!(g.end(), Some(0));
}

#[path = "monitor.rs"]
mod monitor;
