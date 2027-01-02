use super::{Home, PermissionsExt, account_cli, fs, removed, running, saved_phone, setup};
use std::path::PathBuf;

#[path = "../../support/release_scripts.rs"]
mod scripts;

fn prepare(home: &Home, source: &std::path::Path, release: &str) -> PathBuf {
    let exe = home.state("../../../.local/bin/orch");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    assert!(
        std::process::Command::new("/bin/cp")
            .args([source, &exe])
            .status()
            .unwrap()
            .success()
    );
    let curl = home.state("curl");
    fs::write(&curl, format!("#!/bin/sh\n{}", scripts::CURL)).unwrap();
    fs::set_permissions(curl, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        home.state("../../../download"),
        format!("#!/bin/sh\n{release}"),
    )
    .unwrap();
    exe.canonicalize().unwrap()
}

#[test]
fn release_without_remote_restores_the_route_and_keeps_phones() {
    let home = setup();
    let cookie = saved_phone(&home);
    let _job = running(&home);
    let release = scripts::NEW.replace("*) exit 1", "*) exit 2").replace(
        "echo \"orch 99.0.0\"",
        r#"read -r proxy < "$HOME/.orch/state/remote/proxy"
    [ "$proxy" = old ] || exit 1
    echo "orch 99.0.0""#,
    );
    let exe = prepare(&home, &std::env::current_exe().unwrap(), &release);
    let out = account_cli(&home, exe)
        .args(["update", "apply"])
        .capture()
        .unwrap();
    assert!(
        out.exit_status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains("The remote app is not part of this release and is now off.")
    );
    removed(&home);
    super::manage(&home, "on");
    let _next = super::Popup(home.orch(&["background"]).start().unwrap());
    super::wait(&home, "Remote is on");
    assert!(super::super::signed_in(&home, cookie));
    super::manage(&home, "off");
}

#[test]
fn failed_stop_blocks_replacement() {
    let home = setup();
    let _job = running(&home);
    let exe = prepare(
        &home,
        std::path::Path::new(env!("CARGO_BIN_EXE_orch")),
        scripts::NEW,
    );
    let old = exe.metadata().unwrap().len();
    let out = subprocess::Exec::cmd(&exe)
        .env_clear()
        .env("HOME", home.state("../../..").canonicalize().unwrap())
        .env("PATH", home.state(""))
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("HERDR_SOCKET_PATH", home.state("fake.sock"))
        .args(["update", "apply"])
        .capture()
        .unwrap();
    assert!(!out.exit_status.success());
    assert_eq!(old, exe.metadata().unwrap().len());
    assert!(String::from_utf8_lossy(&out.stderr).contains("orch remote"));
    assert!(home.state("background.json").exists());
}

#[test]
fn failed_verification_registers_the_job_again() {
    let home = setup();
    let _job = running(&home);
    let exe = prepare(
        &home,
        &std::env::current_exe().unwrap(),
        &scripts::NEW.replace("99.0.0", "1.0.0"),
    );
    let out = account_cli(&home, exe.clone())
        .args(["update", "apply"])
        .capture()
        .unwrap();
    assert!(!out.exit_status.success());
    assert!(home.state("background.json").exists());
    let calls = fs::read_to_string(home.state("../../../calls")).unwrap();
    let unit = if cfg!(target_os = "macos") {
        "../../../Library/LaunchAgents/orch.remote.plist"
    } else {
        "../../../.config/systemd/user/orch.remote.service"
    };
    let text = fs::read_to_string(home.state(unit)).unwrap();
    assert!(text.contains(exe.to_str().unwrap()));
    assert!(!text.contains("(deleted)"));
    assert!(calls.matches("kickstart").count() >= 2 || calls.matches("restart").count() >= 2);
}

#[test]
fn remote_release_restarts_the_enabled_job() {
    let home = setup();
    let _job = running(&home);
    let release = scripts::NEW.replace(
        "case \"$1\" in",
        r#"if [ "$1" = remote ]; then echo "$*" >> "$HOME/calls"; exit 0; fi
case "$1" in"#,
    );
    let exe = prepare(&home, &std::env::current_exe().unwrap(), &release);
    let out = account_cli(&home, exe)
        .args(["update", "apply"])
        .capture()
        .unwrap();
    assert!(out.exit_status.success());
    assert!(home.state("background.json").exists());
    let calls = fs::read_to_string(home.state("../../../calls")).unwrap();
    assert_eq!(calls.matches("remote restart-background").count(), 1);
}

#[path = "recovery.rs"]
mod recovery;
