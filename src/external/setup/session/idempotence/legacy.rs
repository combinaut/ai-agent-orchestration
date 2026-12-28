use super::{
    Command, Error, Event, ExitStatusExt, Path, Session, env, fs, setup_fixture, setup_sandbox,
};
use crate::{domain::setup::Action, external::setup::uninstall::Plan};
use rustix::process::{Signal, getpid, kill_process};
use std::{fmt::Write, os::unix::fs::symlink};

const KEY: &str = "ORCH_TEST_LEGACY_FAILURE";
const TEST: &str = "failed_upgrade_uninstalls_old_hooks_and_plugins";

#[test]
fn failed_upgrade_uninstalls_old_hooks_and_plugins() {
    match env::var(KEY).as_deref() {
        Ok("check") => check(),
        Ok(mode) => fail(mode),
        Err(_) => {
            for mode in [
                "kill",
                "error",
                "complete",
                "restore",
                "resume",
                "bridge-kill",
            ] {
                let tmp = setup_fixture::Home::new();
                let root = tmp.path().canonicalize().unwrap();
                setup_sandbox::tools(&root);
                let out = setup_sandbox::isolated(&root, &env::current_exe().unwrap())
                    .arg(TEST)
                    .arg("--nocapture")
                    .env(KEY, "check")
                    .env("FAIL_MODE", mode)
                    .output()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "{mode}: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
        }
    }
}

fn check() {
    let home = env::current_dir().unwrap().join("home");
    seed(&home);
    let mode = env::var("FAIL_MODE").unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .arg(TEST)
        .arg("--nocapture")
        .env(KEY, &mode)
        .env(
            "ORCH_LEGACY_UPDATE",
            if mode == "bridge-kill" { "1" } else { "0" },
        )
        .status()
        .unwrap();
    if matches!(mode.as_str(), "kill" | "resume" | "bridge-kill") {
        assert_eq!(status.signal(), Some(Signal::KILL.as_raw()));
    } else {
        assert!(status.success());
    }
    if matches!(mode.as_str(), "resume" | "bridge-kill") {
        resume(mode == "bridge-kill");
    }
    if matches!(mode.as_str(), "resume" | "restore") {
        check_restore(&home);
    } else {
        check_uninstall(&home);
    }
}

fn resume(bridge: bool) {
    let session = Session::open(false, Some("herdr".into())).unwrap();
    if bridge {
        assert!(
            session
                .facts
                .settings
                .notices
                .iter()
                .any(|n| n.contains("interrupted"))
        );
    }
    super::install(&session);
}

fn check_uninstall(home: &Path) {
    let kept = Plan::load().unwrap().unwrap().remove(false).unwrap();
    assert!(!home.join(".claude/.orch-links").exists());
    assert!(!home.join(".claude/hooks/guard-bash.py").is_symlink());
    let settings = fs::read_to_string(home.join(".claude/settings.json")).unwrap();
    assert!(settings.contains("my-command"));
    for script in [
        "guard-bash.py",
        "orch-update-check.sh",
        "statusline-command.sh",
        "orch guard",
        "orch statusline",
        "orch update hook",
    ] {
        assert!(!settings.contains(script), "{settings}");
    }
    assert!(!home.join("plugins").exists());
    assert!(kept.is_empty(), "{kept:?}");
}

fn fail(mode: &str) {
    let session = Session::open(false, Some("herdr".into())).unwrap();
    if matches!(mode, "complete" | "restore") {
        return super::install(&session);
    }
    let result = session.apply(&session.config, |_, action, event| {
        let interrupted = matches!(mode, "resume" | "bridge-kill");
        if interrupted && matches!(event, Event::Done) && matches!(action, Action::Merge(..)) {
            kill_process(getpid(), Signal::KILL).unwrap();
        }
        if interrupted || !matches!(event, Event::Start) {
            return Ok(());
        }
        if mode == "kill" {
            kill_process(getpid(), Signal::KILL).unwrap();
        }
        Err(Error::Probe("fixture error".into()))
    });
    assert!(matches!(result, Err(Error::Probe(ref msg)) if msg.starts_with("fixture error")));
}

fn seed(home: &Path) {
    let claude = home.join(".claude");
    let repo = claude.join("ai-agent-orchestration");
    fs::create_dir_all(claude.join("hooks")).unwrap();
    fs::create_dir_all(repo.join("hooks")).unwrap();
    fs::create_dir_all(claude.join("coordinator/questions")).unwrap();
    fs::write(claude.join("coordinator/questions/old"), "old").unwrap();
    fs::write(claude.join("coordinator/user-todo.md"), "old").unwrap();
    let mut manifest = String::new();
    for name in [
        "hooks/guard-bash.py",
        "hooks/orch-update-check.sh",
        "statusline-command.sh",
    ] {
        let link = claude.join(name);
        fs::write(repo.join(name), "script").unwrap();
        symlink(repo.join(name), &link).unwrap();
        writeln!(manifest, "{}", link.display()).unwrap();
    }
    fs::write(claude.join(".orch-links"), manifest).unwrap();
    let doc = serde_json::json!({
        "hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"command":"my-command"},{"command":"ORCH_CONFIG=/config python3 ~/.claude/hooks/guard-bash.py"}]}],
        "SessionStart":[{"hooks":[{"command":"bash ~/.claude/hooks/orch-update-check.sh"}]}]},
        "statusLine":{"type":"command","command":"bash ~/.claude/statusline-command.sh"}
    });
    fs::write(claude.join("settings.json"), doc.to_string()).unwrap();
    let plugin = repo.join("env/herdr/todo-plugin");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(
        home.join("plugins"),
        format!("- combinaut.todo [local:{}]\n", plugin.display()),
    )
    .unwrap();
}

#[test]
fn bridge_restores_old_links_on_apply_error() {
    let key = "ORCH_LEGACY_UPDATE";
    if env::var_os(key).is_none() {
        return super::run_isolated("bridge_restores_old_links_on_apply_error", key, "1");
    }
    let home = env::current_dir().unwrap().join("home");
    seed(&home);
    let before = super::Tree::capture(&home, false, &[]);
    let session = Session::open(false, Some("herdr".into())).unwrap();
    let result = session.apply(&session.config, |_, action, event| {
        if matches!(event, Event::Done) && matches!(action, Action::Plugin(_)) {
            return Err(Error::Probe("fixture error".into()));
        }
        Ok(())
    });
    assert!(
        matches!(result, Err(Error::Probe(ref msg)) if msg.starts_with("fixture error")),
        "{result:?}"
    );
    assert!(Plan::load().unwrap().is_none());
    before.compare(&super::Tree::capture(&home, false, &[]));
    super::install(&session);
}

mod restore;
use restore::check_restore;
