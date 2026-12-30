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
if [ "$target" = live ]; then read -r pid <pid; kill -0 "$pid" 2>/dev/null || target=free; fi
[ "$target" = live ] && echo '{"Foreground":{"one":{"TCP":{"443":{"HTTPS":true}},"Web":{"mac.demo.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:8765"}}}}}}}' && exit
[ "$target" = old ] && echo '{"TCP":{"443":{"HTTPS":true}},"Web":{"mac.demo.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:3333"}}}}}' && exit
echo '{}' ;;
'serve --https=443 off') echo free >proxy ;;
'serve --bg --https=443 http://127.0.0.1:3333') echo old >proxy ;;
'serve --https=443 http://127.0.0.1:8765') echo $$ >pid; echo live >proxy; exec /bin/sleep 60 ;;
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
    let home = Home::new();
    let fake = home.state("tailscale");
    fs::write(&fake, FAKE).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(home.state("proxy"), "old\n").unwrap();
    let (mut screen, slave) = terminal();
    let same = || slave.try_clone().unwrap();
    let child = home
        .orch(&[])
        .stdin(same())
        .stdout(same())
        .stderr(same())
        .start()
        .unwrap();
    let child = Popup(child);
    let mut view = Screen::ready(&mut screen);
    view.wait_for(&mut screen, "Keep it");
    screen.write_all(b"\r").unwrap();
    view.wait_for(&mut screen, "Yes, replace it");
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
    screen.write_all(b"\r").unwrap();
    view.wait_for(&mut screen, "Name of this device");
    screen.write_all(b"\r").unwrap();
    view.wait_for(&mut screen, "new code");
    screen.write_all(b"q").unwrap();
    let status = child
        .0
        .wait_timeout(Duration::from_secs(15))
        .unwrap()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
    assert!(!home.state("route.json").exists());
}
