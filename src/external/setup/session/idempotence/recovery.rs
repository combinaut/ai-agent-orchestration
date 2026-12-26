use super::{Command, Event, ExitStatusExt, Session, env, fs, install, run_isolated};
use crate::{domain::setup::Action, external::setup::uninstall::Plan};
use rustix::process::{Signal, getpid, kill_process};

#[test]
fn offline_plugin_stop_allows_retry() {
    let test = "offline_plugin_stop_allows_retry";
    let key = "ORCH_TEST_OFFLINE_STOP";
    if env::var_os(key).is_none() {
        return run_isolated(test, key, "1");
    }
    let home = env::current_dir().unwrap().join("home");
    fs::create_dir(&home).unwrap();
    fs::write(home.join("offline"), "").unwrap();
    let session = Session::open(false, Some("herdr".into())).unwrap();
    let error = session
        .apply(&session.config, |_, action, event| {
            if matches!(event, Event::Done) && matches!(action, Action::Plugin(_)) {
                return Err(std::io::Error::from(std::io::ErrorKind::Interrupted).into());
            }
            Ok(())
        })
        .unwrap_err();
    let message = error.to_string();
    assert!(
        matches!(error, super::Error::Io(e) if e.kind() == std::io::ErrorKind::Interrupted),
        "{message}"
    );
    assert_eq!(message.lines().count(), 1);
    assert!(
        message.contains("herdr plugin unlink") && !message.contains("server_not_running"),
        "{message}"
    );
    assert!(!session.backup.exists());
    drop(session);
    install(&Session::open(false, Some("herdr".into())).unwrap());
    let plugins = fs::read_to_string(home.join("plugins")).unwrap();
    assert_eq!(plugins.lines().count(), 6);
}

fn crash() {
    let session = Session::open(false, Some("herdr".into())).unwrap();
    session
        .apply(&session.config, |_, action, event| {
            if matches!(event, Event::Done) && matches!(action, Action::Plugin(_)) {
                kill_process(getpid(), Signal::KILL).unwrap();
            }
            Ok(())
        })
        .unwrap();
    panic!("plugin not installed");
}

#[test]
fn interrupted_install_remains_uninstallable() {
    let test = "interrupted_install_remains_uninstallable";
    let key = "ORCH_TEST_CRASH";
    match env::var(key).as_deref() {
        Ok("kill") => return crash(),
        Ok("recover") => (),
        _ => return run_isolated(test, key, "recover"),
    }
    let home = env::current_dir().unwrap().join("home");
    fs::create_dir(&home).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .arg(test)
        .env(key, "kill")
        .status()
        .unwrap();
    assert_eq!(status.signal(), Some(Signal::KILL.as_raw()));
    assert!(home.join(".claude/settings.json").exists());
    install(&Session::open(false, Some("herdr".into())).unwrap());
    Plan::load().unwrap().unwrap().remove(false).unwrap();
    assert!(!home.join(".claude/settings.json").exists());
    assert!(!home.join(".local/bin/orch-signal").is_symlink());
    assert!(!home.join("plugins").exists());
}

#[test]
fn upgrade_adopts_legacy_installation() {
    if env::var_os("ORCH_TEST_UPGRADE").is_none() {
        return run_isolated(
            "upgrade_adopts_legacy_installation",
            "ORCH_TEST_UPGRADE",
            "1",
        );
    }
    let home = env::current_dir().unwrap().join("home");
    let claude = home.join(".claude");
    fs::create_dir_all(&claude).unwrap();
    let first = Session::open(false, Some("herdr".into())).unwrap();
    let (config, keys) = first.facts.integration.keys.as_ref().unwrap();
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(config, keys).unwrap();
    let rules = claude.join("CLAUDE.md");
    fs::write(
        &rules,
        format!("personal\n{}", first.facts.instructions.snippet),
    )
    .unwrap();
    seed_legacy(&claude);
    migrate_settings(&home);
    Plan::load().unwrap().unwrap().remove(false).unwrap();
    assert_eq!(fs::read_to_string(rules).unwrap(), "personal\n");
    assert_eq!(fs::read_to_string(config).unwrap().trim(), "");
    assert_legacy_cleanup(&claude);
}

fn migrate_settings(home: &std::path::Path) {
    fs::write(
        home.join(".claude/orchestration.toml"),
        concat!(
            "# To-do status directory; empty means ~/.claude/coordinator/status\n",
            "# The clone install.sh keeps up to date and links into ~/.claude; empty means ~/.claude/ai-agent-orchestration\n",
            "# Env adapter install.sh runs without --env (a directory under env/); empty means herdr, \"none\" skips the env step\n",
            "# install.sh links a Herdr plugin that opens the to-do view\n",
            "# install.sh links the AI usage popup\n",
            "# install.sh links a Herdr plugin that opens a popup\n",
            "pr.author='me'\n",
        ),
    )
    .unwrap();
    install(&Session::open(false, Some("herdr".into())).unwrap());
    let migrated = fs::read_to_string(home.join(".orch/settings.toml")).unwrap();
    assert!(migrated.contains("# To-do status directory; empty means ~/.orch/status"));
    assert!(migrated.contains("pr.author='me'"));
    assert!(!migrated.contains("install.sh"), "{migrated}");
    assert!(
        migrated
            .contains("# Optional local checkout for setup. Empty selects a versioned release.")
    );
    assert_eq!(migrated.matches("# orch setup links").count(), 3);
}

fn assert_legacy_cleanup(claude: &std::path::Path) {
    assert!(!claude.join("old-tool").is_symlink());
    let settings = claude.join("settings.json");
    let json: serde_json::Value = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    assert_eq!(
        json["permissions"]["allow"],
        serde_json::json!(["Read(mine)"])
    );
}

fn seed_legacy(claude: &std::path::Path) {
    let link = claude.join("old-tool");
    let target = claude.join("ai-agent-orchestration/old-tool");
    std::os::unix::fs::symlink(target, &link).unwrap();
    fs::write(claude.join(".orch-links"), format!("{}\n", link.display())).unwrap();
    let permissions = serde_json::json!({"permissions":{"allow":["Read(mine)","Bash(heavy-slot stop *)","Bash(python3 ~/.claude/coordinator/watchers/bind-self.py --output ~/.claude/coordinator/watchers/bindings/*)"]}});
    let settings = claude.join("settings.json");
    fs::write(&settings, permissions.to_string()).unwrap();
}
