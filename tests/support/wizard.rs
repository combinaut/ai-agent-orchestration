use super::terminal;
use super::{Path, fs, home};

fn launch(root: &Path, slave: &fs::File) -> terminal::Popup {
    terminal::Popup(
        subprocess::Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .arg("setup")
            .env_clear()
            .env("HOME", root)
            .env("TMPDIR", root.join("bin"))
            .env("TERM", "xterm-256color")
            .env(
                "PATH",
                format!(
                    "{}/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
                    root.display()
                ),
            )
            .env("ORCH_ENV", "none")
            .env("ORCH_PR_AUTHOR", "")
            .env("ORCH_HERDR_BIN", "")
            .env("ORCH_HERDR_SOCKET", "")
            .env("ORCH_PROVIDERS", "")
            .env("ORCH_PI_SMART_MODEL", "")
            .env("ORCH_REPO_URL", super::setup_fixture::origin(root))
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}
fn wizard(root: &Path, first: bool) {
    use std::io::Write;
    use terminal::{picture, restored, terminal};
    let (mut master, slave) = terminal();
    let before = rustix::termios::tcgetattr(&slave).unwrap();
    let child = launch(root, &slave);
    let screen = picture(&mut master, b"\x1b[?2026l");
    if first {
        assert!(screen.contains("Check this machine"), "{screen}");
        master.write_all(b"\r\t\rtester\r\t\r\r").unwrap();
    } else {
        assert!(screen.contains("up to date"), "{screen}");
        master.write_all(b"q\r").unwrap();
    }
    let last = picture(&mut master, b"\x1b[?1049l");
    if first {
        assert!(
            last.contains("Installed") && last.contains("login") && last.contains("PATH setup"),
            "{last}"
        );
        assert!(!last.contains("Restart Herdr"));
    }
    assert_eq!(exit(&child).code(), Some(0));
    restored(&slave, &before);
}

#[test]
fn termination_restores_wizard_and_leaves_install_unapplied() {
    use rustix::process::{Pid, Signal, kill_process};
    use terminal::{picture, restored, terminal};
    let temp = home();
    let root = temp.path();
    let (mut master, slave) = terminal();
    let before = rustix::termios::tcgetattr(&slave).unwrap();
    let before_files = fs::read_dir(root.join(".claude")).unwrap().count();
    let child = launch(root, &slave);
    picture(&mut master, b"\x1b[?2026l");
    assert_eq!(
        fs::read_dir(root.join(".claude")).unwrap().count(),
        before_files
    );
    let pid = Pid::from_raw(child.0.pid().try_into().unwrap()).unwrap();
    kill_process(pid, Signal::TERM).unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert_eq!(
        exit(&child).code(),
        Some(128 + u32::try_from(Signal::TERM.as_raw()).unwrap())
    );
    restored(&slave, &before);
    assert!(!root.join(".claude/ai-agent-orchestration").exists());
    assert!(!root.join(".claude/.orch-links").exists());
}

#[test]
fn wizard_installs_then_reopens_at_plan() {
    let tmp = home();
    wizard(tmp.path(), true);
    let config = fs::read_to_string(tmp.path().join(".claude/orchestration.toml")).unwrap();
    assert_eq!(
        config.parse::<toml::Table>().unwrap()["pr"]["author"].as_str(),
        Some("tester")
    );
    wizard(tmp.path(), false);
}

#[test]
fn changed_config_with_identical_plan_blocks_apply() {
    use std::io::Write;
    let tmp = home();
    let root = tmp.path();
    let config = root.join(".claude/orchestration.toml");
    fs::write(&config, "# reviewed\n").unwrap();
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    terminal::picture(&mut master, b"\x1b[?2026l");
    fs::write(&config, "# changed\n").unwrap();
    master.write_all(b"\r\t\t\r").unwrap();
    let refusal = terminal::picture(&mut master, b"review setup");
    assert!(refusal.contains("installation changed"), "{refusal}");
    master.write_all(b"q").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    exit(&child);
    assert_eq!(fs::read_to_string(config).unwrap(), "# changed\n");
    assert!(!root.join(".claude/ai-agent-orchestration").exists());
    assert!(!root.join(".claude/.orch-install.lock").is_symlink());
}

#[test]
fn wizard_confirms_undo_and_shows_live_sessions() {
    use std::io::Write;
    let temp = home();
    let root = temp.path();
    super::install(root, false);
    let sessions = root.join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    fs::write(sessions.join(format!("{}.json", std::process::id())), "{}").unwrap();
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    let screen = terminal::picture(&mut master, b"\x1b[?2026l");
    assert!(
        screen.contains("Live Claude") && screen.contains("undo setup"),
        "{screen}"
    );
    master.write_all(b"u").unwrap();
    terminal::picture(&mut master, b"Rest");
    assert!(root.join(".orch/setup/journal/complete").is_file());
    master.write_all(b"\r\r").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(exit(&child).success());
    assert!(!root.join(".orch/setup/journal").exists());
}

#[test]
fn interactive_service_answers_override_empty_exports() {
    use std::io::Write;
    let tmp = home();
    let root = tmp.path();
    super::services::managers(root);
    fs::write(root.join(".claude/orchestration.toml"),
        "watchers.service=true\npr.author='me'\nmodels.coordinator='c'\nmodels.architect='a'\nherdr.bin=''\nherdr.socket=''\n").unwrap();
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    terminal::picture(&mut master, b"\x1b[?2026l");
    master
        .write_all(b"\r\t\r\x15/answer/herdr\r\x1b[B\r\x15/answer/socket\r\t\r\r")
        .unwrap();
    let screen = terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(exit(&child).success(), "{screen}");
    let unit = if cfg!(target_os = "macos") {
        "macos/orch.coord-watcher-context.plist"
    } else {
        "linux/orch.coord-watcher-context.service"
    };
    let path = root.join(".claude/coordinator/watchers/service").join(unit);
    let rendered = fs::read_to_string(path).unwrap();
    assert!(
        rendered.contains("/answer/herdr") && rendered.contains("/answer/socket"),
        "{rendered}"
    );
    assert!(root.join("bin/services").is_file());
}

#[test]
fn signed_in_github_login_fills_author() {
    use std::io::Write;
    let tmp = home();
    let root = tmp.path();
    fs::write(
        root.join("bin/gh"),
        "#!/bin/sh\ntest \"$*\" = 'api user --jq .login' || exit 1\necho octocat\n",
    )
    .unwrap();
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    terminal::picture(&mut master, b"\x1b[?2026l");
    master.write_all(b"\r\t").unwrap();
    terminal::picture(&mut master, b"octocat");
    master.write_all(b"q").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(exit(&child).success());
}

fn exit(child: &terminal::Popup) -> subprocess::ExitStatus {
    child
        .0
        .wait_timeout(std::time::Duration::from_secs(20))
        .unwrap()
        .expect("wizard exit")
}
