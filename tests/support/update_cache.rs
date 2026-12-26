use super::{CURL, DIRECT, Kit, script};
use std::{
    fs,
    io::Write,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

#[test]
fn popup_retries_pending_setup_after_cached_release_check() {
    use super::{
        popup::start,
        terminal::{Screen, terminal},
    };
    let kit = Kit::new(DIRECT);
    script(
        &kit.file("curl"),
        &super::CURL.replace("99.0.0", env!("CARGO_PKG_VERSION")),
    );
    assert_eq!(kit.run("hook", true).stdout, Vec::<u8>::new());
    let state = kit.file(".orch/state");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("update.refresh"),
        format!("v{}", env!("CARGO_PKG_VERSION")),
    )
    .unwrap();
    script(&kit.file("git"), "exit 1");
    let (mut master, slave) = terminal();
    let child = start(&kit, "update", &slave);
    let mut screen = Screen::ready(&mut master);
    screen.wait_for(&mut master, "need a refresh");
    master.write_all(b"u").unwrap();
    let result = screen.wait_for(&mut master, "Update failed");
    assert!(result.contains("orch setup failed"), "{result}");
    master.write_all(b"\x1b").unwrap();
    assert!(child.0.wait().unwrap().success());
    assert!(state.join("update.refresh").exists());
}

#[test]
fn twenty_hooks_share_one_fetch() {
    let kit = Kit::new(DIRECT);
    script(&kit.file("curl"), &format!("/bin/sleep 0.2\n{CURL}"));
    let children = (0..20)
        .map(|index| {
            kit.command("hook")
                .env("ORCH_HOME", kit.file(&format!("orch-{index}")))
                .env("ORCH_UPDATE_POPUP_DIR", kit.file(&format!("popup-{index}")))
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect::<Vec<_>>();
    for child in children {
        assert!(child.wait_with_output().unwrap().status.success());
    }
    assert_eq!(kit.calls().matches("releases/latest").count(), 1);
}

#[test]
fn hook_caches_an_available_release() {
    let kit = Kit::new(DIRECT);
    let first = kit.run("hook", true).stdout;
    assert!(String::from_utf8_lossy(&first).contains("v99.0.0"));
    for _ in 1..20 {
        assert_eq!(kit.run("hook", true).stdout, first);
    }
    assert_eq!(kit.calls().matches("releases/latest").count(), 1);
}

#[test]
fn hook_caches_current_and_failed_requests() {
    for response in [
        format!(r#"echo '{{"tag_name":"v{}"}}'"#, env!("CARGO_PKG_VERSION")),
        "exit 1".into(),
    ] {
        let kit = Kit::new(DIRECT);
        script(
            &kit.file("curl"),
            &format!("echo fetched >> \"$HOME/calls\"\n{response}"),
        );
        assert_eq!(kit.run("hook", true).stdout, Vec::<u8>::new());
        assert_eq!(kit.run("hook", true).stdout, Vec::<u8>::new());
        assert_eq!(kit.calls(), "fetched\n");
    }
}

#[test]
fn apply_waits_for_a_check() {
    let kit = Kit::new(DIRECT);
    script(
        &kit.file("curl"),
        &format!(
            r#"echo start >> "$HOME/curl-started"
if [ ! -f "$HOME/checking" ]; then
    : > "$HOME/checking"
    while [ ! -f "$HOME/release-check" ]; do /bin/sleep 0.02; done
fi
{CURL}"#
        ),
    );
    let mut check = kit.command("check").stdout(Stdio::null()).spawn().unwrap();
    wait_until(&kit.file("checking"), &mut check, "check did not start");
    let mut apply = kit
        .command("apply")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for_lock(&kit.file(".orch/state/update.lock"), &mut apply);
    assert_waiting_for_check(&kit, &mut apply);
    fs::write(kit.file("release-check"), "").unwrap();
    let applied = apply.wait_with_output().unwrap();
    assert!(check.wait_with_output().unwrap().status.success());
    assert!(applied.status.success(), "{applied:?}");
    assert!(kit.calls().ends_with("refreshed\n"));
}

fn assert_waiting_for_check(kit: &Kit, apply: &mut std::process::Child) {
    let settle = Instant::now() + Duration::from_millis(150);
    while Instant::now() < settle {
        assert!(
            apply.try_wait().unwrap().is_none(),
            "apply exited before check finished"
        );
        let started = fs::read_to_string(kit.file("curl-started")).unwrap();
        assert_eq!(
            started.lines().count(),
            1,
            "apply started fetching before check released lock"
        );
        thread::park_timeout(Duration::from_millis(20));
    }
}

fn wait_until(path: &std::path::Path, child: &mut std::process::Child, message: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !path.try_exists().unwrap() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "{message}: exited early"
        );
        assert!(Instant::now() < deadline, "{message}");
        thread::park_timeout(Duration::from_millis(10));
    }
}

fn wait_for_lock(path: &std::path::Path, child: &mut std::process::Child) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(file) = fs::File::open(path)
            && matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock))
        {
            return;
        }
        assert!(
            child.try_wait().unwrap().is_none(),
            "apply exited before locking"
        );
        assert!(
            Instant::now() < deadline,
            "apply did not acquire update.lock"
        );
        thread::park_timeout(Duration::from_millis(10));
    }
}

#[test]
fn brew_and_direct_keep_distinct_offers_in_one_home() {
    let mut kit = super::brew::brew_kit("98.0.0");
    let brew_exe = kit.exe.clone();
    let direct_exe = kit.file(DIRECT);
    fs::create_dir_all(direct_exe.parent().unwrap()).unwrap();
    super::copy_executable(&brew_exe, &direct_exe);

    kit.exe.clone_from(&direct_exe);
    assert!(String::from_utf8_lossy(&kit.run("hook", true).stdout).contains("v99.0.0"));
    kit.exe = brew_exe;
    assert!(String::from_utf8_lossy(&kit.run("hook", true).stdout).contains("v98.0.0"));
    kit.exe = direct_exe;
    assert!(String::from_utf8_lossy(&kit.run("hook", true).stdout).contains("v99.0.0"));
    assert_eq!(kit.calls().matches("releases/latest").count(), 1);
}
