use super::super::{manage, managers, removed};
use super::{Home, account_cli, fs, prepare, running, scripts, setup};
use std::os::unix::fs::PermissionsExt;

fn apply(home: &Home, release: &str) -> subprocess::Capture {
    let exe = prepare(home, &std::env::current_exe().unwrap(), release);
    account_cli(home, exe)
        .args(["update", "apply"])
        .capture()
        .unwrap()
}

fn check_restart(probe: &str, restart: i32) {
    let home = setup();
    managers(&home);
    manage(&home, "on");
    let release = format!(
        r#"
case "$*" in
 'remote --help') {probe};;
 'remote restart-background') echo restart >> "$HOME/calls"; exit {restart};;
esac
{}"#,
        scripts::NEW
    );
    let out = apply(&home, &release);
    assert!(out.exit_status.success());
    let calls = fs::read_to_string(home.state("../../../calls")).unwrap();
    assert_eq!(calls.lines().filter(|s| *s == "restart").count(), 1);
    assert!(calls.contains("refreshed"));
    assert!(!home.state("../update.refresh").exists());
    assert!(home.state("background.json").exists());
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        text.matches("orch remote on").count(),
        usize::from(restart != 0)
    );
    if restart != 0 {
        assert!(text.contains("Orch was updated but the remote app is off"));
    }
}

#[test]
fn hanging_probe_keeps_opt_in_and_finishes_setup() {
    check_restart("exec /bin/sleep 30", 1);
}

#[test]
fn failed_probe_still_attempts_restart() {
    check_restart("exit 1", 0);
}

#[test]
fn failed_restart_reports_the_update_and_refreshes_setup() {
    check_restart("exit 0", 1);
}

#[test]
fn refused_stop_has_one_recovery_command() {
    let home = setup();
    let _job = running(&home);
    for manager in ["launchctl", "systemctl"] {
        fs::write(home.state(manager), "#!/bin/sh\n[ \"$1\" = print ]\n").unwrap();
    }
    let out = apply(&home, scripts::NEW);
    assert!(!out.exit_status.success());
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(!text.contains("orch setup"));
    assert_eq!(text.matches("orch remote").count(), 1);
    assert!(home.state("background.json").exists());
}

#[test]
fn updater_restores_an_abandoned_route_without_a_daemon() {
    let home = setup();
    managers(&home);
    manage(&home, "on");
    let journal = home.state("route.json");
    fs::write(
        &journal,
        r#"{"host":"mac.demo.ts.net","port":4433,"previous":"http://127.0.0.1:3333"}"#,
    )
    .unwrap();
    fs::set_permissions(journal, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(home.state("proxy"), "free\n").unwrap();
    let out = apply(&home, &scripts::NEW.replace("*) exit 1", "*) exit 2"));
    assert!(out.exit_status.success());
    removed(&home);
}

#[test]
fn interrupted_update_explains_how_to_resume_sharing() {
    let home = setup();
    managers(&home);
    manage(&home, "on");
    let release = scripts::NEW.replace(
        "echo \"orch 99.0.0\"",
        r#"updater=$PPID
    echo ready > "$HOME/paused"
    for i in 1 2 3 4 5 6 7 8 9 10; do
      kill -0 "$updater" 2>/dev/null || break
      /bin/sleep 0.1
    done
    exit 1"#,
    );
    let exe = prepare(&home, &std::env::current_exe().unwrap(), &release);
    let updater = super::super::Popup(
        account_cli(&home, exe)
            .args(["update", "apply"])
            .start()
            .unwrap(),
    );
    super::super::until(|| home.state("../../../paused").exists());
    drop(updater);
    let status = home.run(&["status"]);
    assert!(status.text.contains("off because of an update"));
    assert!(status.text.contains("orch remote on"));
    manage(&home, "on");
    assert!(!home.run(&["status"]).text.contains("because of an update"));
}
