use super::{CURL, DIRECT, Kit, script};
use std::{
    fs,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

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
            r#"if [ ! -f "$HOME/checking" ]; then
    lock="$HOME/.orch/state/update.lock"
    /bin/mv "$lock" "$HOME/checking" || exit 1
    while [ ! -f "$lock" ]; do /bin/sleep 0.02; done
fi
{CURL}"#
        ),
    );
    let mut check = kit.command("check").stdout(Stdio::null()).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !kit.file("checking").try_exists().unwrap() {
        assert!(check.try_wait().unwrap().is_none(), "check exited early");
        assert!(Instant::now() < deadline, "check did not start");
        thread::sleep(Duration::from_millis(10));
    }
    let applied = kit.command("apply").output().unwrap();
    assert!(check.wait_with_output().unwrap().status.success());
    assert!(applied.status.success(), "{applied:?}");
    assert!(kit.calls().ends_with("refreshed\n"));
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
