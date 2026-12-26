use super::*;

#[test]
fn retry_refreshes_an_older_install_without_a_record() {
    let temp = home();
    let root = temp.path();
    prepare(root);
    let old = root.join(".orch/releases/1.0.0/skills/example");
    fs::create_dir_all(&old).unwrap();
    let link = root.join(".claude/skills/example");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(old, &link).unwrap();
    let manifest = root.join(".orch/setup/links");
    fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    fs::write(manifest, format!("{}\n", link.display())).unwrap();
    retry(root);
}

fn prepare(root: &Path) {
    let exe = root.join(".local/bin/orch");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_orch"), &exe).unwrap();
    let curl = root.join("bin/curl");
    fs::write(
        &curl,
        format!(
            "#!/bin/sh\necho '{{\"tag_name\":\"v{}\"}}'\n",
            env!("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
}

fn run(root: &Path, args: &[&str], success: bool) -> String {
    let mut cmd = Command::new(root.join(".local/bin/orch"));
    let output = setup_command::configure(&mut cmd, root, "none")
        .env("ORCH_PROVIDERS", "claude,codex")
        .env("ORCH_WATCHERS_SERVICE", "0")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.success(), success, "{output:?}");
    String::from_utf8(if success {
        output.stdout
    } else {
        output.stderr
    })
    .unwrap()
}

fn retry(root: &Path) {
    let check = run(root, &["update", "check"], true);
    assert!(check.contains("need a refresh"), "{check}");
    assert!(run(root, &["update", "apply"], true).contains("Updated"));
    assert!(!root.join(".orch/state/update.refresh").exists());
}

#[test]
fn retry_finishes_setup_with_current_links() {
    let temp = home();
    let root = &temp.path().canonicalize().unwrap();
    prepare(root);
    run(root, &["setup"], true);
    let pending = root.join(".orch/state/update.refresh");
    let manifest = fs::read_to_string(root.join(".orch/setup/links")).unwrap();
    let link = manifest.lines().find(|s| s.contains("/skills/")).unwrap();
    fs::remove_file(link).unwrap();
    std::os::unix::fs::symlink(root.join(".orch/releases/1.0.0/skills/example"), link).unwrap();
    let codex = root.join(".codex");
    let agents = codex.join("AGENTS.md");
    let original = fs::read_to_string(&agents).unwrap();
    fs::write(&agents, "personal\n").unwrap();
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o555)).unwrap();
    let failure = run(root, &["update", "apply"], false);
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(failure.contains("orch setup failed"), "{failure}");
    assert!(pending.exists());
    assert!(
        fs::read_link(link)
            .unwrap()
            .starts_with(root.join(".orch/releases").join(env!("CARGO_PKG_VERSION")))
    );
    retry(root);
    assert!(fs::read_to_string(agents).unwrap().contains(&original));
    assert!(run(root, &["update", "check"], true).contains("up to date"));
}

#[test]
fn retry_repairs_claude_hooks_with_current_links() {
    let temp = home();
    let root = temp.path();
    prepare(root);
    run(root, &["setup"], true);
    let settings = root.join(".claude/settings.json");
    let original = fs::read_to_string(&settings).unwrap();
    let mut missing: serde_json::Value = serde_json::from_str(&original).unwrap();
    missing.as_object_mut().unwrap().remove("hooks");
    fs::write(&settings, missing.to_string()).unwrap();
    retry(root);
    assert!(
        fs::read_to_string(&settings)
            .unwrap()
            .contains("SessionStart")
    );
    let launcher = root.canonicalize().unwrap().join(".local/bin/orch");
    for name in [".claude/settings.json", ".codex/hooks.json"] {
        let path = root.join(name);
        let current = fs::read_to_string(&path).unwrap();
        let old = current.replace(&format!("{} guard", launcher.display()), "orch guard");
        assert_ne!(old, current);
        fs::write(&path, old).unwrap();
        retry(root);
        assert_eq!(fs::read_to_string(path).unwrap(), current);
        assert!(run(root, &["update", "check"], true).contains("up to date"));
    }
}
