use crate::{Path, fs, home, setup_command};
use std::os::unix::fs::{PermissionsExt, symlink};

fn command(root: &Path, action: &str) -> std::process::Command {
    let mut cmd = setup_command::fixture(root);
    setup_command::configure(&mut cmd, root, "none")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("HERDR_SOCKET_PATH", root.join("socket"))
        .env("CODEX_HOME", root.join(".codex"))
        .env("CLAUDE_CONFIG_DIR", root.join(".claude"))
        .env("XDG_CONFIG_HOME", root.join(".config"))
        .arg(action);
    cmd
}

fn run(cmd: &mut std::process::Command) -> String {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn install(root: &Path) {
    run(&mut command(root, "setup"));
}
fn remove(root: &Path) -> String {
    run(command(root, "uninstall").arg("--yes"))
}

#[test]
fn linked_claude_home() {
    for upgrade in [false, true] {
        let tmp = home();
        let root = tmp.path();
        let path = root.join(".claude");
        fs::rename(&path, root.join("dots")).unwrap();
        symlink("dots", &path).unwrap();
        if upgrade {
            fs::write(path.join("orchestration.toml"), "pr.author='mine'").unwrap();
        }
        install(root);
        install(root);
        assert!(path.is_symlink());
        assert!(root.join("dots/.orch-links").is_symlink());
    }
}

#[test]
fn completed_move_recreates_deleted_targets() {
    for unlink in [false, true] {
        recreate(unlink);
    }
}
fn recreate(unlink: bool) {
    let tmp = home();
    let root = tmp.path();
    fs::write(root.join(".claude/orchestration.toml"), "pr.author='mine'").unwrap();
    install(root);
    fs::remove_file(root.join(".orch/settings.toml")).unwrap();
    if unlink {
        fs::remove_file(root.join(".claude/orchestration.toml")).unwrap();
    }
    for dir in ["reports", "state/slots", "state/gates"] {
        fs::remove_dir_all(root.join(".orch").join(dir)).unwrap();
    }
    install(root);
    assert!(root.join(".orch/settings.toml").is_file());
    for dir in ["worker-reports", "heavy-slots", "coordinator/gates"] {
        assert!(root.join(".claude").join(dir).is_dir(), "{dir}");
    }
}

#[test]
fn personal_targets_survive() {
    let tmp = home();
    let root = tmp.path();
    fs::create_dir(root.join(".orch")).unwrap();
    fs::create_dir(root.join(".codex")).unwrap();
    for (path, target) in [
        (".claude/CLAUDE.md", "instructions"),
        (".codex/AGENTS.md", "agents"),
        (".orch/settings.toml", "config"),
    ] {
        if root.join(path).exists() {
            fs::remove_file(root.join(path)).unwrap();
        }
        fs::write(root.join(target), "pr.author='mine'\n").unwrap();
        symlink(root.join(target), root.join(path)).unwrap();
    }
    install(root);
    install(root);
    remove(root);
    for target in ["instructions", "agents", "config"] {
        let body = fs::read_to_string(root.join(target)).unwrap();
        assert!(body.contains("mine") && !body.contains("orchestration:start"));
    }
}

#[test]
fn profile_hooks_removed_separately() {
    let tmp = home();
    let root = tmp.path();
    let work = root.join("work");
    fs::create_dir(&work).unwrap();
    fs::write(work.join("settings.json"), r#"{"work":1}"#).unwrap();
    install(root);
    run(command(root, "setup").env("CLAUDE_CONFIG_DIR", &work));
    remove(root);
    for (dir, key) in [(root.join(".claude"), "extra"), (work, "work")] {
        let text = fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(
            text.contains(key) && !text.contains("orch guard") && !text.contains("orch update"),
            "{text}"
        );
    }
}

#[test]
fn foreign_legacy_assets_survive() {
    let tmp = home();
    let root = tmp.path();
    let link = root.join(".claude/hooks/guard-bash.py");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(root.join("mine"), &link).unwrap();
    fs::write(root.join(".claude/.orch-links"), link.to_str().unwrap()).unwrap();
    let font = root
        .join(if cfg!(target_os = "macos") {
            "Library/Fonts"
        } else {
            ".local/share/fonts"
        })
        .join("HerdrSidebarIcons-Regular.ttf");
    fs::create_dir_all(font.parent().unwrap()).unwrap();
    fs::write(&font, "mine").unwrap();
    install(root);
    remove(root);
    assert!(
        link.is_symlink() && font.is_file(),
        "link={} font={}",
        link.is_symlink(),
        font.is_file()
    );
}

#[test]
fn private_legacy_data() {
    let tmp = home();
    let root = tmp.path();
    let file = root.join(".claude/orchestration.env");
    fs::write(&file, "# private\n").unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
    install(root);
    for name in [".orch", ".orch/settings.toml"] {
        assert_eq!(
            root.join(name).metadata().unwrap().permissions().mode() & 0o077,
            0,
            "{name}"
        );
    }
}

#[path = "move_recovery.rs"]
mod recovery;

#[path = "setup_repairs.rs"]
mod repairs;

#[test]
fn retained_links_keep_the_uninstall_record() {
    let tmp = home();
    let root = tmp.path();
    install(root);
    let dir = root.join(".local/bin");
    let saved = root.join("saved");
    fs::rename(&dir, &saved).unwrap();
    symlink(&saved, &dir).unwrap();
    let summary = run(command(root, "uninstall").args(["--yes", "--delete-data"]));
    assert!(summary.contains("kit links remain"));
    assert!(root.join(".orch/setup/install.json").is_file());
    fs::remove_file(&dir).unwrap();
    fs::rename(saved, &dir).unwrap();
    remove(root);
    assert!(!dir.join("orch-signal").is_symlink());
}
