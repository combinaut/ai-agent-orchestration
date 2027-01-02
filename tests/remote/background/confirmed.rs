use super::*;

fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn slow_manager(home: &Home) {
    for file in ["launchctl", "systemctl"] {
        fs::write(
            home.state(file),
            r#"#!/bin/sh
case "$*" in
    *bootout*|*disable*|*stop*) echo started > "$HOME/stopping"; /bin/sleep 2 ;;
esac
[ "$1" != print ] || [ ! -e "$HOME/stopping" ]
"#,
        )
        .unwrap();
    }
}

#[test]
fn quit_finishes_switch_off() {
    switch_off(false);
}

#[test]
fn killed_popup_cannot_restore_sessions() {
    switch_off(true);
}

fn switch_off(kill: bool) {
    let home = setup();
    managers(&home);
    let cookie = saved_phone(&home);
    keep(&home);
    let service = Popup(home.orch(&["background"]).start().unwrap());
    wait(&home, "Remote is on");
    assert!(signed_in(&home, cookie));
    slow_manager(&home);
    let mut panel = Guide::launch(fixture(&home).arg("--popup"));
    panel.wait("signed in");
    panel.key(b' ');
    panel.wait("sign in again");
    panel.key(b'y');
    panel.wait("Switching off");
    until(|| home.state("../../../stopping").exists());
    if !kill {
        panel.key(b'q');
        assert_eq!(panel.end(), Some(0));
        assert!(!home.state("unregister").exists());
    }
    drop(panel);
    managers(&home);
    restart(&home, &service, cookie);
}

#[test]
fn closing_after_lock_out_keeps_the_phone_signed_out() {
    for kill in [false, true] {
        lock_out(kill);
    }
}

fn lock_out(kill: bool) {
    let home = setup();
    managers(&home);
    let cookie = saved_phone(&home);
    keep(&home);
    let service = Popup(home.orch(&["background"]).start().unwrap());
    wait(&home, "Remote is on");
    assert!(signed_in(&home, cookie));
    let mut panel = Guide::launch(fixture(&home).arg("--popup"));
    panel.wait("signed in");
    panel.key(b'x');
    panel.wait("Lock out Phone 1?");
    let lock = fs::File::create(home.state("devices.lock")).unwrap();
    lock.set_permissions(fs::Permissions::from_mode(0o600))
        .unwrap();
    lock.lock().unwrap();
    panel.key(b'y');
    panel.wait("Locking out");
    if kill {
        drop(panel);
        drop(lock);
    } else {
        panel.key(b'q');
        drop(lock);
        assert_eq!(panel.end(), Some(0));
        assert!(!signed_in(&home, cookie));
    }
    restart(&home, &service, cookie);
}

fn restart(home: &Home, service: &Popup, cookie: tower_sessions::session::Id) {
    stop_service(service);
    fs::remove_file(home.state("url")).unwrap();
    manage(home, "on");
    assert!(!home.state("unregister").exists());
    let _next = Popup(home.orch(&["background"]).start().unwrap());
    until(|| home.state("url").exists());
    wait(home, "Remote is on");
    assert!(!signed_in(home, cookie));
    manage(home, "off");
}

fn stop_service(service: &Popup) {
    if service.0.poll().is_none() {
        let _ = service.0.terminate();
    }
    assert!(
        service
            .0
            .wait_timeout(Duration::from_secs(10))
            .unwrap()
            .is_some()
    );
}

#[test]
fn foreground_start_discards_sessions_from_interrupted_switch_off() {
    let home = setup();
    let cookie = saved_phone(&home);
    fs::write(home.state("unregister"), "{}").unwrap();
    let mut guide = Guide::open(&home);
    assert!(!signed_in(&home, cookie));
    guide.key(b'q');
    assert_eq!(guide.end(), Some(0));
}

#[test]
fn only_cli_off_prints_the_retention_notice() {
    let home = setup();
    managers(&home);
    saved_phone(&home);
    keep(&home);
    let _service = Popup(home.orch(&["background"]).start().unwrap());
    wait(&home, "Remote is on");
    let db = rusqlite::Connection::open(home.state("log.db")).unwrap();
    db.execute(
        "INSERT INTO uploads(device,draft,item,name,size,path,preview,ready,position,expires)
        VALUES('d','m','i','a.pdf',1,?1,0,unixepoch(),0,unixepoch()+86400)",
        [home.state("a.pdf").to_str().unwrap()],
    )
    .unwrap();
    let mut panel = Guide::launch(fixture(&home).arg("--popup"));
    panel.wait("signed in");
    panel.key(b' ');
    panel.wait("sign in again");
    panel.key(b'y');
    let output = crate::terminal::picture(&mut panel.master, b"space switch on");
    panel.key(b'q');
    assert_eq!(panel.end(), Some(0));
    let notice = "Files taken by agents";
    assert!(!output.contains(notice));
    assert!(home.run(&["off"]).text.contains(notice));
}
