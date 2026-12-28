use super::{Path, command, fs, home, install};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

fn seed(root: &Path, name: &str) {
    let file = root.join(".claude").join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "pending").unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn setup_preserves_late_chrome_logs_and_cache() {
    let temp = home();
    let root = temp.path();
    install(root);
    for name in ["host.log", "host.log.1", "owners.json"] {
        seed(root, &format!("chrome-pr-tabs/{name}"));
    }
    let logs = root.join(".orch/logs/pr-tabs");
    fs::write(logs.join("host.log.1"), "existing\n").unwrap();
    install(root);
    install(root);
    let read = |name| fs::read_to_string(logs.join(name)).unwrap();
    assert_eq!(read("host.log"), "pending");
    assert_eq!(read("host.log.1"), "existing\npending");
    assert!(root.join(".orch/state/pr-tabs/owners.json").is_file());
}

const EXAMPLES: &[(&str, &str)] = &[
    ("worker-reports/release/brief", "reports/release/brief"),
    ("heavy-slots/.notes/job", "state/slots/.notes/job"),
    ("context-usage/panes/p", "state/context-usage/panes/p"),
    ("coordinator/status/arch", "status/arch"),
    ("coordinator/notes.lock", "notes/notes.lock"),
    (
        "coordinator/watchers/bindings/parked/worker",
        "state/bindings/parked/worker",
    ),
    (
        "coordinator/watchers/prod-context/coordinator-feed.log",
        "state/watchers/coordinator-feed.log",
    ),
    (
        "coordinator/worker-signals/subagent-wakes/one",
        "state/signals/subagent-wakes/one",
    ),
    ("coordinator/questions/q", "state/questions/q"),
    (
        "coordinator/todo-answers/reply",
        "state/todo/todo-answers/reply",
    ),
    (
        "coordinator/usage-cache.lock",
        "state/usage/usage-cache.lock",
    ),
    (
        "coordinator/quota-popup.json",
        "state/quota/quota-popup.json",
    ),
    ("coordinator/update-popup/request", "state/updates/request"),
    (
        "coordinator/open-work.json",
        "state/open-work/open-work.json",
    ),
    ("coordinator/gates/a", "state/gates/a"),
    ("coordinator/legacy-map.tsv", "state/legacy/legacy-map.tsv"),
    (
        "agent-order-main.json",
        "state/sidebar/agent-order-main.json",
    ),
    ("chrome-pr-tabs/owners.json", "state/pr-tabs/owners.json"),
    ("chrome-pr-tabs/host.log.1", "logs/pr-tabs/host.log.1"),
    ("hooks/guard-bash.log", "logs/guard/guard-bash.log"),
];

fn verify(root: &Path) {
    for (old, new) in EXAMPLES {
        let link = root.join(".claude").join(old);
        let dest = root.join(".orch").join(new);
        assert_eq!(fs::read_to_string(&dest).unwrap(), "pending", "{new}");
        assert_eq!(
            link.metadata().unwrap().ino(),
            dest.metadata().unwrap().ino()
        );
        assert_eq!(dest.metadata().unwrap().mode() & 0o777, 0o600);
    }
}

#[test]
fn shell_install_moves_once_through_a_symlinked_home() {
    let temp = home();
    let alias = tempfile::tempdir().unwrap();
    let root = alias.path().join("home");
    symlink(temp.path(), &root).unwrap();
    fs::write(
        root.join(".claude/orchestration.toml"),
        "install.repo_path='~/.claude/ai-agent-orchestration'\n",
    )
    .unwrap();
    for (name, _) in EXAMPLES {
        seed(&root, name);
    }
    seed(&root, "orchestration.env");
    seed(&root, "skills/personal/SKILL.md");
    let out = command(&root, "none").output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("moved"));
    verify(&root);
    assert!(root.join(".claude/ai-agent-orchestration/.git").exists());
    assert!(root.join(".claude/skills/personal/SKILL.md").is_file());
    assert!(
        fs::read_dir(root.join(".orch/setup/backups"))
            .unwrap()
            .flatten()
            .any(|d| d.path().join("orchestration.toml").is_file()
                && d.path().join("worker-reports/release/brief").is_file())
    );
    assert!(root.join(".claude/orchestration.env").is_file());
    install(&root);
    verify(&root);
}

#[test]
fn env_only_converts_once() {
    let temp = home();
    let root = temp.path();
    let path = root.join(".claude/orchestration.env");
    fs::write(
        &path,
        "ORCH_PR_AUTHOR=initial\nORCH_BIG_REPO_REMOTES=team/repo\n",
    )
    .unwrap();
    let result = command(root, "none").output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(root.join(".orch/repo-snippets/team/repo.toml").is_file());
    assert!(path.with_extension("env.bak").is_file());
    fs::write(path, "ORCH_PR_AUTHOR=ignored").unwrap();
    assert!(command(root, "none").output().unwrap().status.success());
    let text = fs::read_to_string(root.join(".orch/settings.toml")).unwrap();
    assert_eq!(
        text.parse::<toml::Table>().unwrap()["pr"]["author"].as_str(),
        Some("initial")
    );
}

#[test]
fn live_session_and_unrelated_heartbeat_pid_allow_setup() {
    let temp = home();
    let root = temp.path();
    let name = "coordinator/watchers/prod-context/coordinator-feed.monitor";
    seed(root, name);
    fs::write(
        root.join(".claude").join(name),
        format!("1 0 0 0 {}", std::process::id()),
    )
    .unwrap();
    seed(root, &format!("sessions/{}.json", std::process::id()));
    let plan = command(root, "none").arg("plan").output().unwrap();
    assert!(String::from_utf8_lossy(&plan.stdout).contains("Live Claude sessions"));
    install(root);
    assert!(
        root.join(".orch/state/watchers/coordinator-feed.monitor")
            .is_file()
    );
}

#[test]
fn first_upgrade_preserves_displaced_data_in_the_dated_backup() {
    let tmp = home();
    let root = tmp.path();
    let old = root.join(".claude/orchestration.toml");
    fs::write(&old, "pr.author='owner'\n").unwrap();
    fs::create_dir_all(root.join(".orch/state/slots")).unwrap();
    fs::write(root.join(".orch/settings.toml"), "pr.author='trial'\n").unwrap();
    seed(root, "heavy-slots/held");
    let out = command(root, "none").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let dir = Path::new(
        text.lines()
            .find_map(|l| l.strip_prefix("Backup: "))
            .unwrap(),
    );
    assert!(dir.join("heavy-slots/held").is_file());
    assert_eq!(
        fs::read_to_string(dir.join("displaced/settings.toml")).unwrap(),
        "pr.author='trial'\n"
    );
    assert!(fs::read_to_string(old).unwrap().contains("owner"));
    super::runtime::run(&mut command(root, "none"), true);
}
