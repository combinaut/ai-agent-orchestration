use super::{FAKE, Guide, Home, fs, setup};

fn script(home: &Home, command: &str) {
    let fake = FAKE.replace("read -r target", &format!("{command}\nread -r target"));
    fs::write(home.state("tailscale"), fake).unwrap();
}

fn warning(home: &Home) -> Guide {
    let mut g = Guide::open(home);
    script(home, "exit 1");
    g.wait("Cannot check the private route");
    g
}

#[test]
fn loss_supersedes_the_warning() {
    let home = setup();
    let mut g = warning(&home);
    fs::write(home.state("proxy"), "free\n").unwrap();
    fs::write(home.state("tailscale"), FAKE).unwrap();
    g.wait("route changed");
    g.key(b'q');
    assert_eq!(g.end(), Some(0));
}

#[test]
fn warning_blocks_add_device() {
    let home = setup();
    let mut g = warning(&home);
    g.key(b'a');
    fs::write(home.state("tailscale"), FAKE).unwrap();
    g.wait("Remote is on");
    g.stop_sharing();
    assert_eq!(g.end(), Some(0));
}

#[test]
fn warning_names_the_failed_command() {
    let home = setup();
    let mut g = warning(&home);
    g.wait("Tailscale command failed");
    fs::write(home.state("tailscale"), FAKE).unwrap();
    g.stop_sharing();
    assert_eq!(g.end(), Some(0));
}

#[test]
fn failed_quit_explains_how_to_restore_the_proxy() {
    let home = setup();
    let mut g = Guide::open(&home);
    script(&home, "exit 1");
    g.stop_sharing();
    g.wait("orch remote off");
    assert_eq!(g.end(), Some(1));
    assert!(home.state("route.json").exists());
    fs::write(home.state("tailscale"), FAKE).unwrap();
    assert_eq!(home.run(&["off"]).code, Some(0));
    assert_eq!(fs::read_to_string(home.state("proxy")).unwrap(), "old\n");
}

#[test]
fn one_rename_stops_the_route() {
    let home = setup();
    let mut g = Guide::open(&home);
    let fake = FAKE.replace("mac.demo", "new.demo");
    fs::write(home.state("tailscale"), fake).unwrap();
    g.wait("Mac name changed");
    fs::write(home.state("tailscale"), FAKE).unwrap();
    g.key(b'q');
    assert_eq!(g.end(), Some(0));
}

#[test]
fn one_changed_answer_stops_the_route() {
    for (extra, cause) in [
        (r#""AllowFunnel":{"mac.demo.ts.net:443":true}"#, "Funnel"),
        (r#""TCP":{"8443":{"HTTPS":true}}"#, "8443"),
    ] {
        let home = setup();
        let mut g = Guide::open(&home);
        let pid = fs::read_to_string(home.state("pid")).unwrap();
        let once = format!("if [ ! -f seen ]; then echo yes >seen; echo '{{{extra}}}'; exit; fi");
        script(&home, &once);
        g.wait(cause);
        fs::write(home.state("proxy"), "old\n").unwrap();
        g.key(b'r');
        g.wait("address is in use");
        assert_eq!(fs::read_to_string(home.state("pid")).unwrap(), pid);
        g.key(b'q');
        assert_eq!(g.end(), Some(0));
    }
}

#[test]
fn guide_names_the_mac_for_sign_in_on_route_loss_and_retry() {
    let home = setup();
    let mut g = Guide::open(&home);
    let fake = FAKE.replace("Running", "NeedsLogin");
    fs::write(home.state("tailscale"), fake).unwrap();
    assert!(
        g.wait("and try again")
            .contains("Sign in to Tailscale on this Mac")
    );
    g.key(b'r');
    assert!(
        g.wait("run orch remote again")
            .contains("Sign in to Tailscale on this Mac")
    );
    fs::write(home.state("tailscale"), FAKE).unwrap();
    g.key(b'q');
    assert_eq!(g.end(), Some(0));
}

#[test]
fn guide_uses_the_lost_phones_name_for_lock_out() {
    let home = setup();
    let mut g = Guide::open(&home);
    let screen = g.wait("lock-out");
    assert!(screen.contains("orch remote devices"));
    assert!(screen.contains(r#"orch remote lock-out "NAME""#));
    g.stop_sharing();
    assert_eq!(g.end(), Some(0));
}
