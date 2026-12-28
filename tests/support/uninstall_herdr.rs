use super::*;

#[test]
fn uninstall_keeps_personal_empty_lists() {
    for edited in [false, true] {
        let temp = fixture();
        let root = temp.path();
        let mut install = command(root, &["setup"]);
        install.env("ORCH_ENV", "none");
        output(install);
        let path = root.join(SETTINGS);
        let personal = "{ \"hooks\": {\"Stop\": []}, \"permissions\": {\"allow\": []} }";
        let mut doc: serde_json::Value = serde_json::from_str(personal).unwrap();
        if edited {
            let installed: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            doc["statusLine"] = installed["statusLine"].clone();
            fs::write(&path, doc.to_string()).unwrap();
        } else {
            fs::write(&path, personal).unwrap();
        }
        output(command(root, &["uninstall", "--yes"]));
        let text = fs::read_to_string(path).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            serde_json::from_str::<serde_json::Value>(personal).unwrap()
        );
        if !edited {
            assert_eq!(text, personal);
        }
    }
}

#[test]
fn uninstall_prunes_empty_codex_hook_groups() {
    let temp = fixture();
    let root = temp.path();
    setup(root, &["--env", "herdr"]);
    let config = root.join("home/.config/herdr/config.toml");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str("[ui]\n# >>> combinaut.agents tabs\ntab_bar_right = []\n# <<< combinaut.agents tabs\n[theme]\n# >>> combinaut.agents theme\nname = 'dark'\n# <<< combinaut.agents theme\n");
    fs::write(&config, text).unwrap();
    let path = root.join("home/.codex/hooks.json");
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    doc["personal"] = serde_json::json!(true);
    fs::write(&path, doc.to_string()).unwrap();
    output(command(root, &["uninstall", "--yes"]));
    let text = fs::read_to_string(config).unwrap_or_default();
    assert!(
        !text.contains("[ui]") && !text.contains("[theme]"),
        "{text}"
    );
    let remaining: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(remaining["personal"], true);
    for event in ["SessionStart", "PreToolUse"] {
        assert!(remaining["hooks"].get(event).is_none(), "{remaining}");
    }
}

#[test]
fn reinstall_tracks_existing_kit_plugins_only() {
    let temp = fixture();
    let root = temp.path();
    setup(root, &[]);
    let plugins = root.join("home/plugins");
    let other = "- combinaut.other [local:/elsewhere]\n";
    let original = fs::read_to_string(&plugins).unwrap();
    assert_eq!(original.lines().count(), 6);
    fs::write(&plugins, format!("{original}{other}")).unwrap();
    fs::remove_file(root.join("home/.orch/setup/install.json")).unwrap();
    setup(root, &[]);
    let summary = output(command(root, &["uninstall", "--yes"]));
    assert!(
        summary.contains("Herdr plugin combinaut.agents"),
        "{summary}"
    );
    assert_eq!(fs::read_to_string(plugins).unwrap(), other);
}

#[test]
fn offline_unlink_failure_prints_one_recovery_instruction() {
    let temp = fixture();
    let root = temp.path();
    setup(root, &[]);
    fs::write(root.join("home/offline"), "").unwrap();
    let summary = finish(root);
    assert!(!summary.contains("server_not_running"), "{summary}");
    assert_eq!(
        summary.matches("herdr plugin unlink").count(),
        1,
        "{summary}"
    );
}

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

#[test]
fn uninstall_preserves_spacing_and_deleted_sections() {
    for original in ["", "# personal\r\n\r\n"] {
        check_existing_config(original);
    }
}

fn check_existing_config(original: &str) {
    let temp = fixture();
    let root = temp.path();
    let config = root.join("home/.config/herdr/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, original).unwrap();
    setup(root, &["--env", "herdr"]);
    let settings = root.join(SETTINGS);
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    doc.as_object_mut().unwrap().remove("permissions");
    doc["personal"] = true.into();
    fs::write(&settings, doc.to_string()).unwrap();
    output(command(root, &["uninstall", "--yes"]));
    assert_eq!(fs::read_to_string(config).unwrap(), original);
    let remaining: serde_json::Value =
        serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    assert!(remaining.get("permissions").is_none(), "{remaining}");
}
