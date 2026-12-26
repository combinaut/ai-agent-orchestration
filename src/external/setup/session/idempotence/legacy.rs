use super::{
    Command, Error, Event, ExitStatusExt, Path, Session, env, fs, setup_fixture, setup_sandbox,
};
use crate::external::setup::uninstall::Plan;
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
            for mode in ["kill", "error", "complete", "restore", "resume"] {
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
        .status()
        .unwrap();
    if matches!(mode.as_str(), "kill" | "resume") {
        assert_eq!(status.signal(), Some(Signal::KILL.as_raw()));
    } else {
        assert!(status.success());
    }
    if mode == "resume" {
        super::install(&Session::open(false, Some("herdr".into())).unwrap());
    }
    if matches!(mode.as_str(), "resume" | "restore") {
        check_restore(&home);
    } else {
        check_uninstall(&home);
    }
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
        if mode == "resume"
            && matches!(event, Event::Done)
            && matches!(action, crate::domain::setup::Action::Merge(..))
        {
            kill_process(getpid(), Signal::KILL).unwrap();
        }
        if mode == "resume" {
            return Ok(());
        }
        if !matches!(event, Event::Start) {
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

fn check_restore(home: &Path) {
    let root = home.join(".orch");
    let todo = "state/todo/user-todo.md";
    fs::write(root.join(todo), "new").unwrap();
    fs::write(root.join("state/questions/new"), "new").unwrap();
    let settings = home.join(".claude/settings.json");
    let mut current: serde_json::Value =
        serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    current["personal"] = "new".into();
    fs::write(&settings, current.to_string()).unwrap();
    let plan = Plan::load().unwrap().unwrap();
    assert!(plan.has_legacy());
    let (saved, _) = plan.restore().unwrap();
    check_old(home);
    assert!(saved.join("orch/state/questions/new").is_file());
    assert_eq!(
        fs::read_to_string(saved.join("orch").join(todo)).unwrap(),
        "new"
    );
    assert_eq!(
        fs::read_to_string(saved.join("files/.claude/settings.json")).unwrap(),
        current.to_string()
    );
}

fn check_old(home: &Path) {
    assert!(
        fs::read_to_string(home.join(".claude/settings.json"))
            .unwrap()
            .contains("guard-bash.py")
    );
    assert!(home.join(".claude/hooks/guard-bash.py").is_file());
    assert!(
        fs::read_to_string(home.join("plugins"))
            .unwrap()
            .contains(".claude/ai-agent-orchestration/env/herdr/todo-plugin")
    );
    assert_eq!(
        fs::read_to_string(home.join(".claude/coordinator/user-todo.md")).unwrap(),
        "old"
    );
    assert!(home.join(".claude/coordinator/questions/old").is_file());
}
