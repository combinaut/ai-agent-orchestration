use super::{Command, fs, home, install, uninstall};
#[test]
fn todo_writers_preserve_migrated_files() {
    let tmp = home();
    let root = tmp.path();
    install(root);
    for args in [
        &["watch", "todo", "--once"][..],
        &["todo", "--status-dir", ".claude/coordinator/status"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_orch"))
            .env_clear()
            .env("HOME", root)
            .env("PATH", root.join("bin"))
            .env("ORCH_ENV", "none")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_todo_aliases(root);
        install(root);
    }
}

#[test]
fn rerun_archives_older_todo_data() {
    let tmp = home();
    let root = tmp.path();
    install(root);
    seed_runtime_files(root);
    uninstall(root, &["--yes"], "");
    install(root);
    for (name, body, other) in [
        ("user-todo.md", "current", "legacy"),
        ("user-todo-state.json", "legacy", "current"),
        ("user-todo.state.json", "legacy", "current"),
    ] {
        let alias = root.join(".claude/coordinator").join(name);
        assert!(alias.is_symlink());
        assert_eq!(fs::read_to_string(alias).unwrap(), body);
        assert!(
            walkdir::WalkDir::new(root.join(".orch/setup/backups"))
                .into_iter()
                .flatten()
                .any(|e| e.file_name() == name && fs::read_to_string(e.path()).unwrap() == other)
        );
    }
    assert_eq!(
        fs::read_to_string(root.join(".orch/state/open-work/open-work.json")).unwrap(),
        "legacy"
    );
}

fn seed_runtime_files(root: &std::path::Path) {
    for name in [
        "user-todo.md",
        "user-todo.state.json",
        "user-todo-state.json",
        "open-work.json",
    ] {
        let old = root.join(".claude/coordinator").join(name);
        let new = fs::read_link(&old).unwrap();
        fs::remove_file(&old).unwrap();
        fs::write(&old, "legacy").unwrap();
        if name == "open-work.json" {
            continue;
        }
        fs::write(&new, "current").unwrap();
        let older = if name.ends_with("md") { &old } else { &new };
        fs::File::open(older)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
    }
}

fn assert_todo_aliases(root: &std::path::Path) {
    for name in ["user-todo.md", "user-todo.state.json"] {
        let alias = root.join(".claude/coordinator").join(name);
        assert!(alias.is_symlink() && alias.is_file(), "{alias:?}");
    }
}

#[test]
fn upgrade_preserves_todo_dismissals_and_snoozes() {
    let tmp = home();
    let root = tmp.path();
    let old = root.join(".claude/coordinator");
    fs::create_dir_all(&old).unwrap();
    let saved = r#"{"dismissed":["ship"],"later":{"review":4102444800}}"#;
    fs::write(old.join("user-todo-state.json"), saved).unwrap();
    fs::write(old.join("user-todo-state.lock"), "").unwrap();
    install(root);
    for (name, body) in [
        ("user-todo-state.json", saved),
        ("user-todo-state.lock", ""),
    ] {
        let dest = root.join(".orch/state/todo").join(name);
        assert_eq!(fs::read_to_string(&dest).unwrap(), body);
        assert_eq!(fs::read_link(old.join(name)).unwrap(), dest);
    }
}

#[test]
fn uninstall_restores_personal_settings_and_removes_generated_instructions() {
    let tmp = home();
    let root = tmp.path();
    let settings = root.join(".claude/settings.json");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::remove_file(root.join(".claude/CLAUDE.md")).unwrap();
    let original = r#"{"model":"mine","theme":"dark","hooks":{"Stop":[{"hooks":[{"type":"command","command":"mine"}]}]}}"#;
    fs::write(&settings, original).unwrap();
    install(root);
    install(root);
    uninstall(root, &["--yes"], "");
    assert_eq!(fs::read_to_string(settings).unwrap(), original);
    for name in [".claude/CLAUDE.md", ".codex/AGENTS.md"] {
        assert!(!root.join(name).exists(), "{name}");
    }
}

#[test]
fn setup_converts_global_legacy_keys() {
    let temp = home();
    let root = temp.path();
    let path = root.join(".orch/settings.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        "pr.author='mine'\n[legacy]\n# keep me\nextra_pattern='TODO|FIXME'\nexempt_paths=['a.js']",
    )
    .unwrap();
    let setup = || {
        let output = crate::command(root, "none").output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let notes = setup();
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains("TODO|FIXME") && text.contains("exempt") && text.contains("mine"));
    assert!(
        text.contains("# keep me\n# legacy.extra_pattern")
            && text.contains("# legacy.exempt_paths")
    );
    assert_eq!(notes.matches("[[legacy.rules]]").count(), 1, "{notes}");
    assert!(
        notes.contains("repo's .orchestration.local.toml") && notes.contains("exempt ="),
        "{notes}"
    );
    assert!(!setup().contains("[[legacy.rules]]"));
}
