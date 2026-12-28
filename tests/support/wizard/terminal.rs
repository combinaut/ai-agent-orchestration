use super::*;

pub(super) fn launch(root: &Path, slave: &fs::File) -> terminal::Popup {
    let fixture = subprocess::Exec::cmd(std::env::current_exe().unwrap())
        .env_clear()
        .args(crate::setup_command::FIXTURE_ARGS.iter().copied())
        .arg(root);
    run(fixture, root, slave, "none")
}

pub(super) fn launch_rollback(root: &Path, slave: &fs::File) -> terminal::Popup {
    let orch = subprocess::Exec::cmd(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("ORCH_WATCHERS_SERVICE", "0");
    run(orch, root, slave, "herdr")
}

fn run(command: subprocess::Exec, root: &Path, slave: &fs::File, adapter: &str) -> terminal::Popup {
    terminal::Popup(
        command
            .arg("setup")
            .env("HOME", root)
            .env("TMPDIR", root.join("bin"))
            .env("TERM", "xterm-256color")
            .env(
                "PATH",
                format!("{}/bin:/usr/bin:/bin:/usr/sbin:/sbin", root.display()),
            )
            .env("ORCH_ENV", adapter)
            .env("ORCH_HOME", root.join(".orch"))
            .env("CLAUDE_CONFIG_DIR", root.join(".claude"))
            .env("CODEX_HOME", root.join(".codex"))
            .env("XDG_CONFIG_HOME", root.join(".config"))
            .env("HERDR_SOCKET_PATH", root.join("socket"))
            .env("ORCH_PR_AUTHOR", "")
            .env("ORCH_HERDR_BIN", "")
            .env("ORCH_HERDR_SOCKET", "")
            .env("ORCH_PROVIDERS", "")
            .env("ORCH_PI_SMART_MODEL", "")
            .env("ORCH_REPO_URL", crate::setup_fixture::origin(root))
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .stderr(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}
pub(super) fn stopped(master: &mut fs::File, child: &terminal::Popup) {
    let output = terminal::picture(master, b"Setup stopped. Run the same line again to go on.");
    assert!(output.contains("\x1b[?1049l"), "{output}");
    assert_eq!(exit(child).code(), Some(1));
}

pub(super) fn exit(child: &terminal::Popup) -> subprocess::ExitStatus {
    child
        .0
        .wait_timeout(std::time::Duration::from_secs(20))
        .unwrap()
        .expect("wizard exit")
}

#[test]
fn signals_during_clone_preflight_stop_before_the_wizard_and_remove_staging() {
    for signal in ["HUP", "INT"] {
        let temp = home();
        let root = temp.path();
        interrupt_clone(root, signal);
        let (mut master, slave) = terminal::terminal();
        let child = launch_rollback(root, &slave);
        assert_eq!(exit(&child).code(), Some(1));
        assert!(!fs::read_dir(root.join("bin")).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("orch-setup-")
        }));
        let output = terminal::picture(&mut master, b"Setup stopped.");
        assert!(output.contains("Getting the kit"), "{output}");
        assert!(!output.contains("\x1b[?1049h"));
    }
}

fn interrupt_clone(root: &Path, signal: &str) {
    use std::os::unix::fs::PermissionsExt;
    let git = root.join("bin/git");
    fs::write(
        &git,
        format!(
            r#"#!/bin/sh
if [ "$1" = clone ]; then
  if [ "{signal}" = HUP ]; then /usr/bin/git "$@" || exit 1; fi
  kill -{signal} "$PPID"
  exit 1
fi
exec /usr/bin/git "$@"
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&git, fs::Permissions::from_mode(0o755)).unwrap();
}
