use super::terminal;
use super::{Path, fs, home};

const DONE: &str = "Change settings any time: orch setup";

fn launch(root: &Path, slave: &fs::File) -> terminal::Popup {
    terminal::Popup(
        subprocess::Exec::cmd(std::env::current_exe().unwrap())
            .args(crate::setup_command::FIXTURE_ARGS.iter().copied())
            .arg(root)
            .arg("setup")
            .env_clear()
            .env("HOME", root)
            .env("TMPDIR", root.join("bin"))
            .env("TERM", "xterm-256color")
            .env(
                "PATH",
                format!("{}/bin:/usr/bin:/bin:/usr/sbin:/sbin", root.display()),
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
    let mut screen = terminal::Screen::ready(&mut master);
    let tools = screen.wait_for(&mut master, "Which AI tools should the kit use?");
    assert!(tools.contains("Codex"), "{tools}");
    if first {
        master.write_all(b"\r\r\rtester\r\r\r\r").unwrap();
        let done = screen.wait_for(&mut master, DONE);
        assert!(
            done.contains("installed") && done.contains("GitHub"),
            "{done}"
        );
        assert!(!done.contains("Restart Herdr"), "{done}");
        master.write_all(b"\r").unwrap();
    } else {
        master.write_all(&[b'\r'; 6]).unwrap();
        screen.wait_for(&mut master, "up to date");
        master.write_all(b"\x1b").unwrap();
        screen.wait_for(&mut master, "Stop setup?");
        master.write_all(b"\r").unwrap();
    }
    picture(&mut master, b"\x1b[?1049l");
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
fn wizard_installs_then_reopens_at_the_first_question() {
    let tmp = home();
    start::providers(tmp.path());
    wizard(tmp.path(), true);
    assert!(tmp.path().join("focused").is_file());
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
    let mut screen = terminal::Screen::ready(&mut master);
    fs::write(&config, "# changed\n").unwrap();
    master.write_all(b"\r\r\r\r\r\r\r").unwrap();
    let refusal = screen.wait_for(&mut master, "installation changed");
    assert!(!refusal.contains("REFUSED"), "{refusal}");
    master.write_all(b"\x1b").unwrap();
    screen.wait_for(&mut master, "Stop setup?");
    master.write_all(b"\r").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    exit(&child);
    assert_eq!(fs::read_to_string(config).unwrap(), "# changed\n");
    assert!(!root.join(".claude/ai-agent-orchestration").exists());
    assert!(!root.join(".claude/.orch-install.lock").is_symlink());
}

#[test]
fn wizard_confirms_stop_and_shows_live_sessions() {
    use std::io::Write;
    let temp = home();
    let root = temp.path();
    let config = root.join(".claude/orchestration.toml");
    fs::write(config, "providers.enabled=['claude']\n").unwrap();
    super::runtime::run(&mut super::command(root, "none"), true);
    let sessions = root.join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    fs::write(sessions.join(format!("{}.json", std::process::id())), "{}").unwrap();
    let (mut master, slave) = terminal::terminal();
    let child = launch(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(&[b'\r'; 6]).unwrap();
    screen.wait_for(&mut master, "sessions");
    master.write_all(b"\x1b").unwrap();
    screen.wait_for(&mut master, "Stop");
    master.write_all(b"\r").unwrap();
    terminal::picture(&mut master, b"\x1b[?1049l");
    assert!(exit(&child).success());
    assert!(root.join(".orch/setup/journal/complete").exists());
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
    let mut screen = terminal::Screen::ready(&mut master);
    master
        .write_all(b"\r\r\r\r/answer/herdr\r/answer/socket\r\r")
        .unwrap();
    screen.wait_for(&mut master, "Coordinator.");
    master.write_all(b"\x1b").unwrap();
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

#[path = "wizard/author.rs"]
mod author;
#[path = "wizard/start.rs"]
mod start;

fn exit(child: &terminal::Popup) -> subprocess::ExitStatus {
    child
        .0
        .wait_timeout(std::time::Duration::from_secs(20))
        .unwrap()
        .expect("wizard exit")
}
