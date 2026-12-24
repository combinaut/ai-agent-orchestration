use super::*;

#[test]
fn missing_herdr_keeps_integrations() {
    let temp = fixture();
    let root = temp.path();
    setup(root, &[]);
    fs::remove_file(root.join("bin/herdr")).unwrap();
    let summary = finish(root);
    assert!(summary.contains("Herdr was not found"), "{summary}");
    assert!(summary.contains("Herdr Claude integration"), "{summary}");
    assert!(root.join(HOOK).exists());
}

#[test]
fn failed_herdr_removal_keeps_only_the_failed_integration() {
    let temp = fixture();
    let root = temp.path();
    setup(root, &[]);
    let bin = root.join("bin/herdr");
    let script = fs::read_to_string(&bin).unwrap();
    let failure = " 'integration uninstall claude') echo 'hook is busy' >&2; exit 1;;";
    fs::write(
        bin,
        script.replace("case \"$*\" in", &format!("case \"$*\" in\n{failure}")),
    )
    .unwrap();
    let summary = finish(root);
    assert!(
        summary.contains("Herdr Claude integration because") && summary.contains("hook is busy"),
        "{summary}"
    );
    assert!(root.join(HOOK).exists());
    assert!(!root.join(CODEX_HOOK).exists());
}

#[test]
fn linked_config_keeps_codex_integration() {
    let temp = fixture();
    let root = temp.path();
    setup(root, &[]);
    let config = root.join("home/.codex/config.toml");
    let target = root.join("personal.toml");
    fs::rename(&config, &target).unwrap();
    let contents = fs::read(&target).unwrap();
    std::os::unix::fs::symlink(&target, &config).unwrap();
    let summary = finish(root);
    assert!(summary.contains("Herdr Codex integration"), "{summary}");
    assert!(
        summary.contains("symbolic link") && summary.contains("config.toml"),
        "{summary}"
    );
    assert!(root.join(CODEX_HOOK).exists());
    assert!(!root.join(HOOK).exists());
    assert!(config.is_symlink());
    assert_eq!(fs::read(target).unwrap(), contents);
}

fn finish(root: &Path) -> String {
    let mut cmd = command(root, &["uninstall", "--yes"]);
    if !root.join("bin/herdr").exists() {
        cmd.env("PATH", root.join("bin"));
    }
    let summary = output(cmd);
    assert!(!root.join("home/.orch/setup/install.json").exists());
    assert!(!root.join("home/.local/bin/orch-signal").is_symlink());
    let settings = root.join(SETTINGS);
    assert!(!settings.exists() || !fs::read_to_string(settings).unwrap().contains("orch guard"));
    assert_eq!(
        output(command(root, &["uninstall", "--yes"])),
        "Nothing to uninstall.\n"
    );
    summary
}
